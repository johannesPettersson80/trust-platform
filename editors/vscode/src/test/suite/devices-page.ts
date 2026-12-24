// Plays the page of Devices & Connections (specification 25 §5.11) against the extension's own panel: it asks for the
// view as the page does, and carries out the actions that the engine gives with an item. A test of the extension host
// so drives the canvas without a browser.
import * as assert from "assert";
import * as vscode from "vscode";

import type { Action, DevicesView, Runtime } from "../../devicesPanel/webview/types";

const VIEW_TYPE = "trust-network-canvas";
const WAIT_MS = 30_000;

/** A panel of the extension whose messages the test keeps. */
interface Captured {
  readonly viewType: string;
  readonly posted: unknown[];
  receive(message: unknown): void;
}

async function until<T>(what: string, read: () => T | undefined | Promise<T | undefined>): Promise<T> {
  const deadline = Date.now() + WAIT_MS;
  for (;;) {
    const value = await read();
    if (value !== undefined) {
      return value;
    }
    if (Date.now() > deadline) {
      throw new Error(`Timed out waiting for ${what}.`);
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
}

export class DevicesPage {
  private asked = 0;

  private constructor(private readonly panel: Captured) {}

  /** Opens Devices & Connections, whose panel is among the captured `panels`. */
  static async open(panels: readonly Captured[]): Promise<DevicesPage> {
    await vscode.commands.executeCommand("trust-lsp.networkCanvas.open");
    const panel = await until("Devices & Connections", () => panels.find((candidate) => candidate.viewType === VIEW_TYPE));
    panel.receive({ type: "ready" });
    return new DevicesPage(panel);
  }

  async ask<T>(command: string, body: object): Promise<T> {
    const id = ++this.asked;
    this.panel.receive({ type: "ask", id, command, body });
    const answer = await until(`the answer to ${command}`, () =>
      (this.panel.posted as { type?: string; id?: number; result?: T; error?: string }[]).find(
        (message) => message.type === "answer" && message.id === id
      )
    );
    assert.strictEqual(answer.error, undefined, `${command} is answered`);
    return answer.result as T;
  }

  /** What the canvas shows now, read from the runtimes again. */
  async view(): Promise<DevicesView> {
    const { view, error } = await this.ask<{ view?: DevicesView; error?: { message: string } }>("view", {
      gather: "now",
      view: { search: "", hidden_protocols: [], look_around: false, dismissed: [] },
    });
    assert.ok(view, `the engine answers with a view: ${error?.message}`);
    return view;
  }

  /** The card of the runtime at `address`, once `ready` holds for it. */
  async runtime(address: string, ready: (runtime: Runtime) => boolean = () => true): Promise<Runtime> {
    let last: unknown;
    try {
      return await until(`the runtime at ${address} on the canvas`, async () => {
        const { computers, list } = await this.view();
        const all = computers.flatMap((computer) => computer.runtimes);
        const at = new Map(list.rows.map(({ item, cells }) => [item, cells.address]));
        last = all.map(({ id, name, state }) => [name, at.get(id), state.word]);
        return all.find((runtime) => at.get(runtime.id) === address && ready(runtime));
      });
    } catch (error) {
      throw new Error(`${error instanceof Error ? error.message : String(error)} It shows ${JSON.stringify(last)}.`);
    }
  }

  /** Chooses an action as its button does. */
  async press(action: Action): Promise<void> {
    assert.ok(action.enabled, `${action.label} can be chosen: ${action.reason}`);
    const { op } = action;
    if (op.kind === "host") {
      const outcome = await this.ask<{ text?: string; failed?: boolean }>("effect", op.effect);
      assert.ok(!outcome.failed, `${action.label}: ${outcome.text}`);
    } else {
      assert.ok(op.kind === "rust", `${action.label} acts outside the page`);
      const reply = await this.ask<{ ok: boolean; notice?: { text: string } }>("act", {
        op: { action: op.action, payload: op.payload },
        values: {},
      });
      assert.ok(reply.ok, `${action.label}: ${reply.notice?.text}`);
    }
  }
}

/** The action of that name which a runtime's panel offers. */
export function actionOf(runtime: Runtime, id: string): Action {
  const all = [...(runtime.inspector.problem?.fix ?? []), ...runtime.inspector.primary, ...runtime.inspector.secondary];
  const action = all.find((candidate) => candidate.id === id);
  assert.ok(action, `${runtime.name} offers ${id}: ${all.map((candidate) => candidate.id).join(", ")}`);
  return action;
}
