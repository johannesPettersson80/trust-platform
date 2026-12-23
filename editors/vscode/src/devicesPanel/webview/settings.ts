// The settings of an item while the user edits them (specification 25 §5.9): what the project says,
// the user's changes on top of it, and the save. Rust applies and checks the changes; this side
// only keeps them, so that a look at another item loses nothing.

import React from "react";

import type { Bridge } from "./bridge";
import type { ActReply } from "./formTypes";
import type {
  Setting,
  SettingsAnswer,
  SettingsChange,
  SettingsProblem,
  SettingsSection,
} from "./settingsTypes";
import type { Action } from "./types";

/** What the user did with the settings of one item. */
export interface SettingsDraft {
  changes: SettingsChange[];
  /** The texts that the changes were made on, as the answer of that moment named them. */
  revision?: string;
  /** What was typed, by setting, while Rust has not answered it. */
  typed: Record<string, string>;
  /** The section that is open. */
  section?: string;
  /** The entries and groups that the user opened or closed. */
  open: Record<string, boolean>;
  query: string;
}

export type SettingsDrafts = Map<string, SettingsDraft>;

const NOTHING: SettingsDraft = { changes: [], typed: {}, open: {}, query: "" };
/** How long the user stops typing before the changes are checked. */
const CHECK_MS = 220;

/** One name for a setting of a file. */
export const keyOf = (document: string, id: string) => `${document}\n${id}`;

export interface Settings {
  answer?: SettingsAnswer;
  /** Why there is nothing to show. */
  trouble?: string;
  draft: SettingsDraft;
  saving: boolean;
  /** Whether the question before the save is shown. */
  asking: boolean;
  /** What was saved last, until the next change. */
  saved?: { next: Action[]; undo?: Action };
  /** What `Undo` did, why it could not, or what became of changes whose file changed. */
  undone?: { text: string; ok: boolean };
  /** The problems that no setting shows. */
  problems: SettingsProblem[];
  problemOf(section: SettingsSection, setting: Setting): string | undefined;
  valueOf(section: SettingsSection, setting: Setting): string;
  isChanged(section: SettingsSection, setting: Setting): boolean;
  set(section: SettingsSection, setting: Setting, value: string): void;
  /** Adds or removes something, which changes what there is to set. */
  restructure(section: SettingsSection, id: string, op: "add" | "remove", value?: string): void;
  arrange(change: Partial<Pick<SettingsDraft, "section" | "open" | "query">>): void;
  discard(): void;
  /** Saves; what stops a program asks first, and is `confirmed` by the answer to that. */
  save(confirmed?: boolean): void;
  /** Takes the question before the save away. */
  keepEditing(): void;
  undo(): void;
  /** Takes the last save's message away. */
  settle(): void;
  chooseRegistry(): void;
}

export function useSettings(
  bridge: Bridge,
  item: string | undefined,
  drafts: SettingsDrafts,
  /** Called after the project was written, because the canvas shows it too. */
  onWritten: (item?: string) => void,
): Settings {
  const name = item ?? "project";
  const [answer, setAnswer] = React.useState<SettingsAnswer | undefined>(undefined);
  const [trouble, setTrouble] = React.useState<string | undefined>(undefined);
  const [saving, setSaving] = React.useState(false);
  const [asking, setAsking] = React.useState(false);
  const [saved, setSaved] = React.useState<Settings["saved"]>(undefined);
  const [undone, setUndone] = React.useState<Settings["undone"]>(undefined);
  const [draft, setDraftState] = React.useState<SettingsDraft>(() => drafts.get(name) ?? NOTHING);
  const latest = React.useRef({ draft, answer });
  latest.current = { draft, answer };
  /** The values of the project, to see when a change goes back to them. */
  const stored = React.useRef(new Map<string, string>());
  const round = React.useRef(0);
  const timer = React.useRef(0);

  const setDraft = React.useCallback(
    (next: SettingsDraft) => {
      drafts.set(name, next);
      latest.current.draft = next;
      setDraftState(next);
    },
    [drafts, name],
  );

  const ask = React.useCallback(
    async (mode: "open" | "preview" | "save", more: object = {}): Promise<SettingsAnswer | undefined> => {
      const own = ++round.current;
      window.clearTimeout(timer.current);
      const { changes, revision = latest.current.answer?.revision } = latest.current.draft;
      try {
        const reply = await bridge.call<SettingsAnswer>("settings", {
          item,
          mode,
          ...(mode === "open" ? {} : { revision, changes }),
          ...more,
        });
        if (own !== round.current) {
          return undefined;
        }
        if (reply.error !== undefined) {
          setTrouble(reply.error.message);
          return undefined;
        }
        setTrouble(undefined);
        if (mode === "open" || reply.saved) {
          stored.current = valuesOf(reply.sections);
        }
        setAnswer(reply);
        latest.current.answer = reply;
        if (mode !== "open") {
          const { draft } = latest.current;
          const back = reply.taken_back;
          if (back !== undefined) {
            const stays = (document: string) => !back.documents.includes(document);
            const changes = draft.changes.filter(({ document }) => stays(document));
            const typed = Object.entries(draft.typed).filter(([key]) => stays(key.split("\n")[0]));
            setUndone({ text: back.text, ok: false });
            setDraft({ ...draft, changes, typed: Object.fromEntries(typed) });
            return changes.length > 0 ? await again.current("preview") : reply;
          }
          // The changes stand on the text of this answer from now on.
          if (mode === "preview") {
            setDraft({ ...draft, revision: reply.revision });
          }
        }
        return reply;
      } catch (error) {
        if (own === round.current) {
          setTrouble(error instanceof Error ? error.message : String(error));
        }
        return undefined;
      }
    },
    [bridge, item, setDraft],
  );
  const again = React.useRef(ask);
  again.current = ask;

  /** Reads the project again and puts the user's changes on top of it. */
  const reload = React.useCallback(
    async (more?: object) => {
      if ((await ask("open", more)) !== undefined && latest.current.draft.changes.length > 0) {
        await ask("preview", more);
      }
    },
    [ask],
  );
  React.useEffect(() => {
    void reload();
    const stop = bridge.listen((message) => {
      if (message.type === "refresh" && latest.current.draft.changes.length === 0) {
        void ask("open");
      }
    });
    return () => {
      round.current++;
      window.clearTimeout(timer.current);
      stop();
    };
  }, [ask, bridge, reload]);

  const changed = (next: SettingsDraft, wait: number) => {
    setSaved(undefined);
    setUndone(undefined);
    setAsking(false);
    const first = draft.changes.length === 0;
    setDraft({ ...next, revision: first ? answer?.revision : draft.revision });
    window.clearTimeout(timer.current);
    round.current++;
    timer.current = window.setTimeout(
      () => void ask(next.changes.length === 0 ? "open" : "preview"),
      wait,
    );
  };

  const problems = answer?.problems ?? [];
  const inTree = React.useMemo(() => valuesOf(answer?.sections ?? []), [answer]);
  return {
    answer,
    trouble,
    draft,
    saving,
    asking,
    saved,
    undone,
    problems: problems.filter(
      ({ document, id }) => id === undefined || !inTree.has(keyOf(document, id)),
    ),
    problemOf: (section, { id }) =>
      problems.find((problem) => problem.document === section.document && problem.id === id)?.text,
    valueOf: (section, setting) =>
      draft.typed[keyOf(section.document, setting.id)] ?? setting.value ?? "",
    isChanged: (section, { id }) =>
      draft.changes.some((change) => change.document === section.document && change.id === id),
    set(section, setting, value) {
      const { document } = section;
      const key = keyOf(document, setting.id);
      const lastStructural = draft.changes.map(({ op }) => op !== "set").lastIndexOf(true);
      const others = draft.changes.filter(
        (change, index) =>
          index <= lastStructural || change.document !== document || change.id !== setting.id,
      );
      const same =
        lastStructural < 0 && setting.kind !== "secret" && stored.current.get(key) === value;
      const { [key]: _, ...typed } = draft.typed;
      changed(
        {
          ...draft,
          changes: same
            ? others
            : [
                ...others,
                {
                  document,
                  id: setting.id,
                  op: "set",
                  ...(setting.kind === "secret" ? { secret: value } : { value }),
                },
              ],
          typed: same ? typed : { ...typed, [key]: value },
        },
        setting.kind === "text" || setting.kind === "number" || setting.kind === "secret"
          ? CHECK_MS
          : 0,
      );
    },
    restructure(section, id, op, value) {
      // The entries after a removed one move up, so what was typed for them comes back with the
      // answer instead of staying beside the wrong name.
      changed(
        {
          ...draft,
          changes: [...draft.changes, { document: section.document, id, op, value }],
          typed: {},
        },
        0,
      );
    },
    arrange: (change) => setDraft({ ...draft, ...change }),
    discard() {
      changed({ ...draft, changes: [], typed: {} }, 0);
    },
    save(confirmed = false) {
      // Rust writes nothing that stops a program without the user's yes.
      if (!confirmed && answer?.asks !== undefined) {
        setAsking(true);
        return;
      }
      setAsking(false);
      setSaving(true);
      void ask("save", { confirmed }).then((reply) => {
        setSaving(false);
        if (reply?.saved) {
          setDraft({ ...latest.current.draft, changes: [], typed: {} });
          setSaved({ next: reply.next ?? [], undo: reply.undo });
          onWritten(reply.item);
        } else if (reply !== undefined && reply.taken_back === undefined) {
          const changed = reply.problems.find(({ document }) => document === "");
          if (changed !== undefined) {
            // The file changed meanwhile: the changes stand on its new text from now on.
            setUndone({ text: changed.text, ok: false });
            void ask("preview");
          } else if (reply.asks !== undefined && !confirmed) {
            // Saved before the answer to the last change was there: the question comes now.
            setAsking(true);
          }
        }
      });
    },
    keepEditing: () => setAsking(false),
    undo() {
      const op = saved?.undo?.op;
      if (op?.kind !== "rust") {
        return;
      }
      void bridge
        .call<ActReply>("act", { op: { action: op.action, payload: op.payload }, values: {} })
        .then((reply) => {
          setSaved(undefined);
          setUndone({ text: reply.notice?.text ?? "", ok: reply.ok });
          void ask("open");
          onWritten();
        })
        .catch((error: unknown) => setTrouble(String(error)));
    },
    settle() {
      setSaved(undefined);
      setUndone(undefined);
    },
    chooseRegistry() {
      void ask("open", { pick: "registry" }).then((reply) => {
        if (reply !== undefined && latest.current.draft.changes.length > 0) {
          void ask("preview");
        }
      });
    },
  };
}

/** Every value of the sections, by setting. */
function valuesOf(sections: SettingsSection[]): Map<string, string> {
  const values = new Map<string, string>();
  const read = (document: string, settings: Setting[]) => {
    for (const setting of settings) {
      values.set(keyOf(document, setting.id), setting.value ?? "");
      read(document, setting.nodes ?? []);
    }
  };
  sections.forEach((section) => read(section.document, section.nodes));
  return values;
}

/** The settings that `query` finds, each with the names of what holds it. */
export function findSettings(
  sections: SettingsSection[],
  query: string,
): { section: SettingsSection; setting: Setting; within: string[] }[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const found: { section: SettingsSection; setting: Setting; within: string[] }[] = [];
  const look = (section: SettingsSection, settings: Setting[], within: string[]) => {
    for (const setting of settings) {
      const { label, key, help, details } = setting;
      const text = [section.title, ...within, label, key, help ?? "", details ?? ""]
        .join(" ")
        .toLowerCase();
      const holds = (setting.nodes ?? []).length > 0 || setting.kind === "group";
      if (!holds && words.every((word) => text.includes(word))) {
        found.push({ section, setting, within });
      }
      look(section, setting.nodes ?? [], [...within, setting.label].filter(Boolean));
    }
  };
  sections.forEach((section) => look(section, section.nodes, []));
  // A name says more than a description that happens to have the word.
  const rank = ({ setting }: { setting: Setting }) =>
    words.every((word) => setting.label.toLowerCase().includes(word)) ? 0 : 1;
  return found.sort((a, b) => rank(a) - rank(b));
}
