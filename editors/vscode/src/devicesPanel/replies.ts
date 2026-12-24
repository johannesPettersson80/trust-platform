// The replies of the engine with what they ask of VS Code carried out (specification 25 §5.11). An
// action that takes a while is answered twice: at once that it runs on, and later, with a view,
// what came of it.

import type { HostEffect, Outcome } from "./effects";

type Values = Record<string, unknown>;

/** The members of the server's replies that the host reads; it passes everything on. */
export interface Reply {
  readonly view?: { readonly project?: { readonly root?: string } };
  /** What came of an action, in words for the user. */
  readonly notice?: { readonly text?: string };
  readonly effects?: readonly HostEffect[];
  /** The action runs on: what comes of it is among the `operations_done` of a later view. */
  readonly pending?: { readonly operation: string };
  readonly operations_done?: readonly (Reply & { readonly operation: string })[];
}

export class Replies {
  /**
   * What the user typed for the actions that run on. Their effects need it later, and no answer of
   * the engine repeats a secret.
   */
  private readonly typed = new Map<string, Values>();

  constructor(private readonly run: (effect: HostEffect, values: Values) => Promise<Outcome>) {}

  /** The answer to a question in which the user typed `values`, for the page. */
  async carryOut(reply: Reply, values: Values): Promise<object> {
    if (reply.pending !== undefined) {
      this.typed.set(reply.pending.operation, values);
    }
    const done = await Promise.all(
      (reply.operations_done ?? []).map((late) => {
        const typed = this.typed.get(late.operation) ?? {};
        this.typed.delete(late.operation);
        return this.perform(late, typed);
      }),
    );
    return {
      ...(await this.perform(reply, values)),
      ...(reply.operations_done === undefined ? {} : { operations_done: done }),
    };
  }

  /** The reply with why one of its effects failed; the effects after that one are left out. */
  private async perform(reply: Reply, values: Values): Promise<object> {
    for (const effect of reply.effects ?? []) {
      const outcome = await this.run(effect, values);
      if (outcome.failed) {
        return { ...reply, ok: false, close_pane: false, trouble: outcome.text ?? "" };
      }
    }
    return reply;
  }
}
