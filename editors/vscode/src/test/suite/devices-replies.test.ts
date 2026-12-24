import * as assert from "assert";

import type { HostEffect, Outcome } from "../../devicesPanel/effects";
import { Replies } from "../../devicesPanel/replies";

// Specification 25 §5.11 and §6.4: the engine asks VS Code to keep what the user typed, and no answer
// of the engine repeats a secret.

const KEEP: HostEffect = { kind: "store_secret", endpoint: "tls://192.0.2.7:9901", field: "token" };
const LABEL: HostEffect = { kind: "store_label", endpoint: "tls://192.0.2.7:9901", label: "Press" };

interface Done {
  readonly effect: HostEffect;
  readonly values: Record<string, unknown>;
}

function replies(outcomes: Partial<Record<HostEffect["kind"], Outcome>> = {}) {
  const done: Done[] = [];
  const all = new Replies((effect, values) => {
    done.push({ effect, values });
    return Promise.resolve(outcomes[effect.kind] ?? {});
  });
  return { all, done };
}

suite("Devices & Connections replies", () => {
  test("a slow action still has what the user typed when its result comes", async () => {
    // A runtime that took longer than a moment to answer used to be added with an empty token, and
    // then asked for a login for ever.
    const { all, done } = replies();
    await all.carryOut({ pending: { operation: "op-7" } }, { token: "press-1234" });
    assert.deepStrictEqual(done, []);

    // A view between the two, and the result of another action, take nothing away.
    await all.carryOut({ operations_done: [] }, {});
    await all.carryOut({ operations_done: [{ operation: "op-6", effects: [LABEL] }] }, {});
    await all.carryOut({ operations_done: [{ operation: "op-7", effects: [KEEP] }] }, {});
    assert.deepStrictEqual(done, [
      { effect: LABEL, values: {} },
      { effect: KEEP, values: { token: "press-1234" } },
    ]);
  });

  test("a result of a slow action is passed on, with why its effect failed", async () => {
    const { all, done } = replies({ store_secret: { failed: true, text: "The keyring is locked." } });
    const notice = { text: "Added." };
    const reply = { operations_done: [{ operation: "op-1", notice, effects: [KEEP, LABEL] }] };
    const shown = (await all.carryOut(reply, {})) as { operations_done: Record<string, unknown>[] };
    assert.strictEqual(shown.operations_done.length, 1);
    const [late] = shown.operations_done;
    assert.strictEqual(late.operation, "op-1");
    assert.strictEqual(late.trouble, "The keyring is locked.");
    assert.strictEqual(late.ok, false);
    assert.strictEqual(done.length, 1, "the effects after the failed one are left out");
  });

  test("an answer without effects passes unchanged", async () => {
    const { all } = replies();
    const reply = { view: { project: { root: "/plant" } } };
    assert.deepStrictEqual(await all.carryOut(reply, {}), reply);
  });
});
