// The window that sets up a simulated plant (specification 47 §6). It asks Rust for the draft, its
// tables and the signals of the program, renews the signals' values while it is open, and hands
// what the user saves back to the action that Rust gave with the draft.

import React from "react";

import type { Bridge } from "../bridge";
import type { Notice, PendingAction } from "../formTypes";
import { NoticeBox } from "../ItemPanel";
import type { Action } from "../types";
import type { PlantDraft } from "./editorModel";
import type { AskPlant, PlantEditAnswer, PlantEditorTables } from "./editorSession";
import { PlantDraftPanel } from "./PlantDraftPanel";
import type { PlantSignalCatalog } from "./signalCatalog";

const SIGNALS_MS = 3_000;

interface Opened {
  draft: PlantDraft;
  tables: PlantEditorTables;
  signals: PlantSignalCatalog;
  /** Saves the draft over the state that was opened. */
  save: Action;
}

/** An answer of the engine, or why there is none. */
async function answered<T extends object>(bridge: Bridge, body: object): Promise<T> {
  const reply = await bridge.call<T & { error?: { message: string } }>("plant", body);
  if (reply.error !== undefined) {
    throw new Error(reply.error.message);
  }
  return reply;
}

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function PlantWindow({
  bridge,
  runtime,
  plant,
  notice,
  pending,
  onAction,
  onDismiss,
  onClose,
}: {
  bridge: Bridge;
  runtime: string;
  /** The plant on the canvas; without it the window adds one. */
  plant?: string;
  notice?: Notice;
  pending?: PendingAction;
  onAction: (action: Action, values?: Record<string, unknown>) => void;
  onDismiss: (notice: Notice) => void;
  onClose: () => void;
}) {
  const [opened, setOpened] = React.useState<Opened | undefined>(undefined);
  const [trouble, setTrouble] = React.useState<string | undefined>(undefined);
  const [changed, setChanged] = React.useState(false);
  const [leaving, setLeaving] = React.useState(false);
  React.useEffect(() => {
    let left = false;
    answered<Opened>(bridge, { runtime, plant, operation: "open" }).then(
      (reply) => !left && setOpened(reply),
      (error: unknown) => !left && setTrouble(reasonOf(error)),
    );
    return () => {
      left = true;
    };
  }, [bridge, runtime, plant]);
  const open = opened !== undefined;
  React.useEffect(() => {
    if (!open) {
      return undefined;
    }
    let timer = 0;
    const renew = async () => {
      try {
        const signals = await answered<PlantSignalCatalog>(bridge, {
          runtime,
          plant,
          operation: "signals",
        });
        setOpened((current) => current && { ...current, signals });
      } catch {
        // The signals that are shown stay; the next round asks again.
      }
      if (timer !== -1) {
        timer = window.setTimeout(() => void renew(), SIGNALS_MS);
      }
    };
    timer = window.setTimeout(() => void renew(), SIGNALS_MS);
    return () => {
      window.clearTimeout(timer);
      timer = -1;
    };
  }, [open, bridge, runtime, plant]);
  const ask = React.useCallback<AskPlant>(
    async (request) => {
      try {
        return {
          ok: true,
          answer: await answered<PlantEditAnswer>(bridge, {
            runtime,
            plant,
            operation: "edit",
            ...request,
          }),
        };
      } catch (error) {
        return { ok: false, message: reasonOf(error) };
      }
    },
    [bridge, runtime, plant],
  );
  const setDraft = React.useCallback(
    (draft: PlantDraft) => setOpened((current) => current && { ...current, draft }),
    [],
  );
  const change = React.useCallback(
    (draft: PlantDraft) => {
      setChanged(true);
      setDraft(draft);
    },
    [setDraft],
  );
  const leave = React.useRef(onClose);
  leave.current = () => (changed ? setLeaving(true) : onClose());
  const box = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    box.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) {
        event.preventDefault();
        leave.current();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      before?.focus?.();
    };
  }, []);
  return (
    <div className="shade">
      <div
        ref={box}
        className="window plant-window"
        role="dialog"
        aria-modal="true"
        aria-label="Simulated plant"
        tabIndex={-1}
      >
        {opened === undefined ? (
          <div className="plant-waiting">
            {trouble === undefined ? (
              <p className="working" role="status">
                Opening the plant…
              </p>
            ) : (
              <>
                <p role="alert">{trouble}</p>
                <button type="button" className="button" onClick={onClose}>
                  Close
                </button>
              </>
            )}
          </div>
        ) : (
          <PlantDraftPanel
            draft={opened.draft}
            signalCatalog={opened.signals}
            tables={opened.tables}
            ask={ask}
            onChange={change}
            onOpened={setDraft}
            onCancel={() => leave.current()}
            onSave={(candidate) => onAction(opened.save, { plant: candidate })}
            saving={pending !== undefined}
          >
            {notice !== undefined && (
              <NoticeBox notice={notice} onAction={onAction} onDismiss={() => onDismiss(notice)} />
            )}
            {leaving && (
              <div className="question" role="alertdialog" aria-label="Close without saving">
                <span>What you changed is not saved.</span>
                <span className="row">
                  <button type="button" className="button small danger" onClick={onClose}>
                    Close without saving
                  </button>
                  <button
                    type="button"
                    autoFocus
                    className="button small"
                    onClick={() => setLeaving(false)}
                  >
                    Keep editing
                  </button>
                </span>
              </div>
            )}
          </PlantDraftPanel>
        )}
      </div>
    </div>
  );
}
