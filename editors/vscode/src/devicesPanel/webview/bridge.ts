// The wire between the panel and the extension host (specification 25 §5.11). The panel asks one
// of the engine's commands and gets its answer; the host only adds what VS Code knows and passes
// both on. Something that only VS Code can do is asked in the same way and answered when it is done.

import type { EquipmentDetails } from "../../hmiBuilder/editor/equipmentDetails";
import type { Notice } from "./formTypes";

/** The engine's commands, and what only VS Code can do. */
export type Command =
  | "view"
  | "act"
  | "browse"
  | "search"
  | "settings"
  | "traffic"
  | "plant"
  | "effect";

/** What the panel keeps for the project between two sessions: how the user arranged it. */
export interface Memory {
  canvas?: { moved: Record<string, { x: number; y: number }>; toggled: string[] };
  /** The protocols that the user hides. */
  hidden?: string[];
  /** The width of the panel at the right. */
  width?: number;
  list?: boolean;
  /** Whether the canvas shows every free place. */
  editing?: boolean;
  /** The found things that the user put aside, until the next search. */
  dismissed?: string[];
}

/** What the host sends without being asked. */
export type HostMessage =
  | { type: "memory"; memory: Memory }
  /** A command of VS Code wants an item shown, or a pane opened. */
  | { type: "show"; item?: string; pane?: "add" | "issues" | "discover"; tab?: string }
  /** What came of an action that VS Code itself asked for, such as an installation. */
  | { type: "say"; notice: Notice }
  /** The equipment of an HMI page whose connections are open, what they are, or what `Apply` did. */
  | {
      type: "equipment";
      instance: string;
      details?: EquipmentDetails;
      error?: string;
      applied?: { error?: string };
    }
  | { type: "refresh" };

export interface Bridge {
  /** Asks the engine or VS Code. The promise fails when the language server does not answer. */
  call<T>(command: Command, body: object): Promise<T>;
  /** The user chose another project. */
  choose(project: string): void;
  remember(memory: Memory): void;
  /** Something about the equipment that is open; the answer comes as a message. */
  equipment(request: {
    verb: "refresh" | "apply" | "return" | "close";
    revision?: number;
    signals?: Record<string, string>;
  }): void;
  listen(listener: (message: HostMessage) => void): () => void;
}

interface Answer {
  type: "answer";
  id: number;
  result?: unknown;
  error?: string;
}

/** The bridge over VS Code's message channel. */
export function hostBridge(post: (message: unknown) => void): Bridge {
  const waiting = new Map<number, { done: (value: never) => void; fail: (reason: Error) => void }>();
  const listeners = new Set<(message: HostMessage) => void>();
  let ready = false;
  let next = 1;
  window.addEventListener("message", (event: MessageEvent) => {
    const message = event.data as Answer | HostMessage | undefined;
    if (message === undefined || typeof message !== "object") {
      return;
    }
    if (message.type !== "answer") {
      listeners.forEach((listener) => listener(message));
      return;
    }
    const asked = waiting.get(message.id);
    waiting.delete(message.id);
    if (message.error !== undefined) {
      asked?.fail(new Error(message.error));
    } else {
      asked?.done(message.result as never);
    }
  });
  return {
    call<T>(command: Command, body: object) {
      const id = next++;
      return new Promise<T>((done, fail) => {
        waiting.set(id, { done: done as (value: never) => void, fail });
        post({ type: "ask", id, command, body });
      });
    },
    choose: (root) => post({ type: "project", root }),
    remember: (memory) => post({ type: "remember", memory }),
    equipment: (request) => post({ type: "equipment", ...request }),
    listen(listener) {
      listeners.add(listener);
      // The host answers with the memory of the project, which somebody must hear.
      if (!ready) {
        ready = true;
        post({ type: "ready" });
      }
      return () => listeners.delete(listener);
    },
  };
}
