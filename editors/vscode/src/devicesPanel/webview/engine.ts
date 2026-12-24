// The panel's side of the engine (specification 25 §5.11 and §5.14): it asks for the view again
// and again, sends what the user chose, and hands out the results. Rust decides everything: how
// soon to ask again, what an action does, and what its result says.

import React from "react";

import type { Bridge } from "./bridge";
import type { ActReply, Form, Notice, PendingAction } from "./formTypes";
import type { TypedTargets } from "./shelfTypes";
import type { Action, BrowseView, DevicesView, Op } from "./types";

/** What the view depends on. */
export interface Looking {
  search: string;
  hidden_protocols: string[];
  selected?: string;
  /** The runtime for which the window that adds something is open. */
  adding_to?: string;
  /** Whether what stands around this computer is shown. */
  look_around: boolean;
  /** The found things that the user put aside. */
  dismissed: string[];
  /** Whether the options of the search are open. */
  search_options: boolean;
}

interface ViewReply {
  next_refresh_ms: number;
  /** The number of the newest state that was asked for, and of the one that the view shows. */
  wanted: number;
  shown: number;
  view?: DevicesView;
  error?: { code: string; message: string };
  operations_done: (Result & { operation: string })[];
}

/** A result of the engine as the host passes it on. */
type Result = Omit<ActReply, "ok" | "pending"> & {
  /** Why VS Code could not do its part; the rest of the result then does not hold. */
  trouble?: string;
};

/** What came of something that only VS Code can do. */
interface Outcome {
  text?: string;
  failed?: boolean;
  /** The runtime's own panel says why. */
  told?: boolean;
}

/** Something that still runs: the pane it was started from, and the button that started it. */
export interface Working extends PendingAction {
  action?: string;
}

/** What a search says at once; what it finds is in the next views. */
interface SearchReply {
  error?: { code: string; message: string };
}

/** The input whose address a search refused. */
const REFUSED: Record<string, keyof TypedTargets> = {
  invalid_address: "hosts",
  invalid_network: "cidr",
};

/** What the panel does when an action asks it to show something. */
export interface Shell {
  openForm(form: Form): void;
  /** Closes the pane that an action was started from. */
  closePane(pane: string | undefined): void;
  /** Carries out an action of the panel itself: bring an item into view, open a pane. */
  ui(op: Extract<Op, { kind: "ui" }>["ui"]): void;
  /** A search starts: what was put aside is shown again. */
  searching(): void;
}

export interface Engine {
  view?: DevicesView;
  /** Why there is no view, or why it is not renewed. */
  trouble?: string;
  notices: Notice[];
  pending: Working[];
  browse?: BrowseView;
  /** Does what the button in `pane` says. */
  run(action: Action, values?: Record<string, unknown>, pane?: string): void;
  /** Shows a notice at the pane that it names. */
  say(notice: Notice): void;
  dismiss(notice: Notice): void;
  /** Forgets what was wrong in `pane`, which was closed. */
  leave(pane: string): void;
  /** Reads the device that `request` names, and keeps `browse` up to date until it is closed. */
  openBrowse(request: Record<string, unknown>): void;
  /** Reads a group of the open device whose content was left out. */
  openGroup(node: string): void;
  closeBrowse(): void;
  refresh(): void;
}

/** Where a result stands that no pane asked for. */
const NOWHERE = "panel";
/** What the name of an item's panel starts with, before the item. */
const ITEM = "inspector:";
/** What VS Code does with a runtime. The other effects open, show or copy something, and wait for no view. */
const CHANGES: ReadonlySet<unknown> = new Set([
  "start_simulator",
  "stop_simulator",
  "restart_simulator",
  "managed",
  "connect",
  "disconnect",
  "control",
  "set_run_target",
  "prompt_token",
]);
/** Whether the canvas looks different after `effect`: also after Live Values that connects VS Code first. */
const changes = (effect: { kind: string; connect?: unknown }): boolean =>
  CHANGES.has(effect.kind) || (effect.kind === "open_live_values" && effect.connect !== undefined);
const RETRY_MS = 2_000;
const BROWSE_MS = 400;

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** A result in words that did not come from the engine. */
function told(pane: string, text: string, tone: Notice["tone"]): Notice {
  return { pane, tone, text, field_errors: [], actions: [] };
}

export function useEngine(bridge: Bridge, looking: Looking, shell: Shell): Engine {
  const [view, setView] = React.useState<DevicesView | undefined>(undefined);
  const [trouble, setTrouble] = React.useState<string | undefined>(undefined);
  const [notices, setNotices] = React.useState<Notice[]>([]);
  const [pending, setPending] = React.useState<Working[]>([]);
  const [browse, setBrowse] = React.useState<BrowseView | undefined>(undefined);

  const latest = React.useRef({ looking, shell });
  latest.current = { looking, shell };
  /** The second half of an action that waits for the first one's result. */
  const then = React.useRef(new Map<string, { action: Action; op?: Op; pane: string }>());
  /** Results that came before the answer that announces them, with whether the second half follows. */
  const early = React.useRef(new Map<string, boolean>());
  const turns = React.useRef(0);
  const shown = React.useRef("");
  /** What waits for a view of the state after it, which has a number once an answer has told it. */
  const after = React.useRef<{ tell: () => void; state?: number }[]>([]);
  /** Tells what waited for the state that an answer shows. A language server that does not answer, or began to
   *  count again, has none of them. */
  const arrived = React.useCallback((wanted: number, shown: number) => {
    const waiting = after.current.map(({ tell, state = wanted }) => ({ tell, state }));
    const waits = ({ state }: { state: number }) => shown < state && state <= wanted;
    after.current = waiting.filter(waits);
    waiting.filter((each) => !waits(each)).forEach(({ tell }) => tell());
  }, []);

  const say = React.useCallback((notice: Notice) => {
    setNotices((all) => [...all.filter((other) => other.pane !== notice.pane), notice]);
  }, []);
  const settle = React.useCallback(
    (result: Result, pane: string, operation: string | undefined, ok: boolean) => {
      const { notice, trouble } = result;
      const follows = operation === undefined ? undefined : then.current.get(operation);
      if (operation !== undefined) {
        if (!then.current.delete(operation)) {
          early.current.set(operation, ok && trouble === undefined);
        }
        setPending((all) => all.filter((item) => item.operation !== operation));
      }
      if (trouble !== undefined) {
        say(told(notice?.pane ?? follows?.pane ?? pane, trouble, "error"));
        return;
      }
      if (notice !== undefined) {
        say(notice);
      }
      if (result.form !== undefined) {
        latest.current.shell.openForm(result.form);
      } else if (result.close_pane) {
        latest.current.shell.closePane(notice?.pane);
      }
      if (result.open !== undefined) {
        latest.current.shell.ui({ kind: "open", pane: result.open });
      }
      for (const effect of result.effects) {
        if (effect.kind === "select") {
          latest.current.shell.ui({ kind: "focus", item: (effect as unknown as { item: string }).item });
        }
      }
      if (follows?.op !== undefined && ok) {
        runRef.current({ ...follows.action, op: follows.op }, undefined, follows.pane);
      }
    },
    [say],
  );

  /** The runtimes that were started in the last view, so that a start is seen. */
  const running = React.useRef<ReadonlySet<string>>(new Set<string>());
  const settleStarted = React.useCallback((next: DevicesView) => {
    const now = new Set(
      next.computers
        .flatMap((computer) => computer.runtimes)
        .filter((runtime) => runtime.started)
        .map((runtime) => runtime.id),
    );
    const before = running.current;
    running.current = now;
    setNotices((all) => {
      const left = all.filter(
        ({ until_start: id }) => id === undefined || before.has(id) || !now.has(id),
      );
      return left.length === all.length ? all : left;
    });
  }, []);

  const poke = React.useRef<(gather: "auto" | "now") => void>(() => undefined);
  React.useEffect(() => {
    let timer = 0;
    let round = 0;
    const ask = async (gather: "auto" | "now") => {
      const own = ++round;
      window.clearTimeout(timer);
      let wait = RETRY_MS;
      try {
        const reply = await bridge.call<ViewReply>("view", {
          gather,
          view: latest.current.looking,
        });
        // A result comes once, also in an answer that a newer question has overtaken.
        for (const done of reply.operations_done) {
          const tell = () => settle(done, NOWHERE, done.operation, done.notice?.tone !== "error");
          if (done.refresh === "now") {
            after.current.push({ tell });
          } else {
            tell();
          }
        }
        if (own !== round) {
          return;
        }
        wait = reply.next_refresh_ms;
        if (reply.view !== undefined) {
          // Only a view that says something new is drawn again.
          const { generated_ms: _, ...said } = reply.view;
          const text = JSON.stringify(said);
          if (text !== shown.current) {
            shown.current = text;
            setView(reply.view);
            settleStarted(reply.view);
          }
        }
        setTrouble(reply.error?.message);
        arrived(reply.wanted, reply.shown);
      } catch (error) {
        if (own !== round) {
          return;
        }
        setTrouble(reasonOf(error));
        arrived(0, 0);
      }
      timer = window.setTimeout(() => void ask("auto"), wait);
    };
    poke.current = (gather) => void ask(gather);
    void ask("auto");
    return () => {
      round = -1;
      window.clearTimeout(timer);
    };
  }, [arrived, bridge, settle, settleStarted]);
  const refresh = React.useCallback(() => poke.current("now"), []);
  /** Ends once a view shows the state from now on, or no view can be had. */
  const nextState = React.useCallback(
    () =>
      new Promise<void>((tell) => {
        after.current.push({ tell });
        poke.current("now");
      }),
    [],
  );
  /** The button `action` turns until `work` is done. */
  const turning = React.useCallback(
    async <T,>(pane: string, action: string, work: Promise<T>): Promise<T> => {
      const operation = `page-${++turns.current}`;
      setPending((all) => [...all, { operation, pane, action, text: "" }]);
      try {
        return await work;
      } finally {
        setPending((all) => all.filter((item) => item.operation !== operation));
      }
    },
    [],
  );

  const looksAt = JSON.stringify(looking);
  React.useEffect(() => poke.current("auto"), [looksAt]);

  /** What the open choice of variables asks, with its number: the same number reads the answer of a
   *  device, a new one reads the device again. */
  const browsing = React.useRef<{ request?: Record<string, unknown>; seq: number; timer: number }>({
    seq: 0,
    timer: 0,
  });
  const askBrowse = React.useCallback(async () => {
    const { request, seq } = browsing.current;
    window.clearTimeout(browsing.current.timer);
    if (request === undefined) {
      return;
    }
    let again = true;
    try {
      const reply = await bridge.call<BrowseView>("browse", { ...request, seq });
      if (browsing.current.request !== request || browsing.current.seq !== seq) {
        return;
      }
      setBrowse(reply);
      again = reply.loading;
    } catch (error) {
      setTrouble(reasonOf(error));
    }
    if (again && browsing.current.request === request) {
      window.clearTimeout(browsing.current.timer);
      browsing.current.timer = window.setTimeout(() => void askBrowse(), BROWSE_MS);
    }
  }, [bridge]);
  const openBrowse = React.useCallback(
    (request: Record<string, unknown>) => {
      if (browsing.current.request === undefined) {
        setBrowse(undefined);
      }
      browsing.current.request = request;
      browsing.current.seq = Math.max(Date.now(), browsing.current.seq + 1);
      void askBrowse();
    },
    [askBrowse],
  );
  const openGroup = React.useCallback(
    (node: string) => {
      const { request } = browsing.current;
      if (request !== undefined) {
        const open = (request.open as string[] | undefined) ?? [];
        browsing.current.request = { ...request, open: [...open.filter((id) => id !== node), node] };
        void askBrowse();
      }
    },
    [askBrowse],
  );
  const closeBrowse = React.useCallback(() => {
    window.clearTimeout(browsing.current.timer);
    browsing.current.request = undefined;
  }, []);
  React.useEffect(() => closeBrowse, [closeBrowse]);
  // What the project uses may have changed with the view.
  React.useEffect(() => void askBrowse(), [askBrowse, view]);

  const perform = React.useCallback(
    async (
      action: Action,
      op: Op,
      pane: string,
      values?: Record<string, unknown>,
      next?: Op,
    ): Promise<void> => {
      switch (op.kind) {
        case "followed":
          return perform(action, op.first, pane, values, op.then);
        case "ui":
          latest.current.shell.ui(op.ui);
          break;
        case "host": {
          const item = pane.startsWith(ITEM) ? pane.slice(ITEM.length) : undefined;
          const waits = item !== undefined && changes(op.effect);
          const ran = running.current;
          const done = bridge
            .call<Outcome>("effect", op.effect)
            .catch((error): Outcome => ({ text: reasonOf(error), failed: true }));
          const outcome = await turning(
            pane,
            action.id,
            waits ? done.then((came) => nextState().then(() => came)) : done,
          );
          // A start that is said to have failed, and is seen all the same, is no news.
          const started = item !== undefined && running.current.has(item) && !ran.has(item);
          if (outcome.told && item !== undefined) {
            latest.current.shell.ui({ kind: "focus", item });
          } else if (outcome.text && !(outcome.failed && started)) {
            const notice = told(pane, outcome.text, outcome.failed ? "error" : "neutral");
            say({ ...notice, until_start: outcome.failed ? item : undefined });
          }
          if (!waits) {
            poke.current(outcome.told ? "now" : "auto");
          }
          if (outcome.failed) {
            return;
          }
          break;
        }
        case "search": {
          const request = op.request as { verb?: string };
          try {
            const { error } = await bridge.call<SearchReply>("search", { ...request, ...values });
            setNotices((all) => all.filter((notice) => notice.pane !== pane));
            if (error !== undefined) {
              const field = REFUSED[error.code];
              say({
                ...told(pane, error.message, "error"),
                field_errors: field === undefined ? [] : [{ field, message: error.message }],
              });
            } else if (request.verb === "start" || request.verb === "again") {
              latest.current.shell.searching();
            }
          } catch (error) {
            say(told(pane, reasonOf(error), "error"));
          }
          poke.current("auto");
          return;
        }
        case "rust": {
          try {
            const reply = await bridge.call<ActReply & { trouble?: string }>("act", {
              op: { action: op.action, payload: op.payload },
              values: values ?? {},
            });
            const came = reply.pending && early.current.get(reply.pending.operation);
            if (reply.pending !== undefined && came !== undefined) {
              early.current.delete(reply.pending.operation);
              void askBrowse();
              if (came && next !== undefined) {
                return perform(action, next, pane);
              }
            } else if (reply.pending !== undefined) {
              const started = reply.pending;
              then.current.set(started.operation, { action, op: next, pane });
              setPending((all) => [...all, { ...started, action: action.id }]);
              if (reply.notice !== undefined) {
                say(reply.notice);
              }
            } else {
              // A form closes at once; at an item, what came of it is said with the view that shows it.
              const waits = reply.refresh === "now" && pane.startsWith(ITEM);
              if (waits) {
                await turning(pane, action.id, nextState());
              }
              settle(reply, pane, undefined, reply.ok);
              void askBrowse();
              if (reply.ok && next !== undefined) {
                return perform(action, next, pane);
              }
              if (waits) {
                return;
              }
            }
            if (reply.refresh !== "none") {
              poke.current(reply.refresh === "now" ? "now" : "auto");
            }
          } catch (error) {
            say(told(pane, reasonOf(error), "error"));
          }
          return;
        }
      }
      if (next !== undefined) {
        return perform(action, next, pane);
      }
    },
    [askBrowse, bridge, nextState, say, settle, turning],
  );
  /** What was pressed and is not answered yet: a second press of the same, as a double click makes it, asks nothing. */
  const underway = React.useRef(new Set<string>());
  const run = React.useCallback(
    (action: Action, values?: Record<string, unknown>, pane: string = NOWHERE) => {
      const same = JSON.stringify(action.op);
      const press = `${pane} ${same}`;
      if (action.enabled && !underway.current.has(press)) {
        // What a message offered is done with once it is pressed, here or on the card, and what a pane said about the
        // last action once the next one starts there.
        const next = action.op.kind === "ui" ? undefined : pane;
        setNotices((all) =>
          all.filter(
            (notice) =>
              notice.pane !== next && !notice.actions.some(({ op }) => JSON.stringify(op) === same),
          ),
        );
        underway.current.add(press);
        void perform(action, action.op, pane, values).finally(() => underway.current.delete(press));
      }
    },
    [perform],
  );
  const runRef = React.useRef(run);
  runRef.current = run;
  const dismiss = React.useCallback(
    (notice: Notice) => setNotices((all) => all.filter((other) => other !== notice)),
    [],
  );
  /** A pane is closed: what was wrong in it is done with. What came of it stays, as a message. */
  const leave = React.useCallback(
    (pane: string) =>
      setNotices((all) => all.filter((notice) => notice.pane !== pane || notice.tone !== "error")),
    [],
  );
  return {
    view,
    trouble,
    notices,
    pending,
    browse,
    run,
    say,
    dismiss,
    leave,
    openBrowse,
    openGroup,
    closeBrowse,
    refresh,
  };
}
