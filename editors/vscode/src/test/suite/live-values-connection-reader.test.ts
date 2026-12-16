import * as assert from "assert";

import { ConnectionReader, type ConnectionRead, type ConnectionTarget } from "../../io-panel/connectionValues";

// Live Values over the window's connection (specification 25 §4.1): while the panel is visible and the runtime status
// says the window is connected, the panel reads one request at a time at its pace; it stops when it is hidden, when the
// status no longer says so, and shows no answer of a request that ran across a stop.

const CONNECTED: ConnectionTarget = {
  runtimeMode: "online",
  endpoint: "tcp://10.0.0.5:4840",
  projectEndpoint: "",
  windowConnection: true,
};

function wait(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/** A reader whose requests answer when the test lets them, recording what it asked and what it showed. */
function harness(interval = 5) {
  const asked: ConnectionTarget[] = [];
  const shown: ConnectionRead[] = [];
  const pending: Array<() => void> = [];
  const reader = new ConnectionReader(
    (status) => {
      asked.push(status);
      return new Promise<ConnectionRead>((resolve) =>
        pending.push(() => resolve({ connected: true, state: { scan: asked.length } }))
      );
    },
    (read) => shown.push(read),
    interval
  );
  const answer = async () => {
    const next = pending.shift();
    assert.ok(next, "a request waits for its answer");
    next();
    await wait(0);
  };
  return { reader, asked, shown, pending, answer };
}

suite("Live Values connection reader", () => {
  // Catches a panel that reads a runtime the window is not connected to, or reads while it is hidden.
  test("reads only while visible and the status says the window is connected", async () => {
    const { reader, asked } = harness();
    reader.follow({ ...CONNECTED, windowConnection: false }, true);
    reader.follow(CONNECTED, false);
    reader.follow(undefined, true);
    await wait(20);
    assert.deepStrictEqual(asked, []);
    assert.strictEqual(reader.target(), undefined);
  });

  // Catches requests stacked on a slow runtime: the next read is asked only after the answer, one at a time.
  test("asks one request at a time, the next after the answer", async () => {
    const { reader, asked, shown, answer } = harness();
    reader.follow(CONNECTED, true);
    reader.follow(CONNECTED, true);
    await wait(20);
    assert.strictEqual(asked.length, 1, "a second follow starts no second reading");
    await answer();
    assert.deepStrictEqual(shown, [{ connected: true, state: { scan: 1 } }]);
    await wait(20);
    assert.strictEqual(asked.length, 2);
    assert.strictEqual(reader.target(), CONNECTED);
    reader.stop();
  });

  // Catches stale rows after Disconnect or a hidden panel: an answer that arrives after a stop is not shown, and a
  // reading that starts again after the stop runs alone.
  test("a stop drops the answer in flight and a new reading runs alone", async () => {
    const { reader, asked, shown, answer } = harness();
    reader.follow(CONNECTED, true);
    await wait(20);
    reader.stop();
    reader.follow(CONNECTED, true);
    await wait(20);
    assert.strictEqual(asked.length, 2, "the new reading asks once");
    await answer();
    assert.deepStrictEqual(shown, [], "the stopped request's answer is not shown");
    await wait(20);
    assert.strictEqual(asked.length, 2, "the stopped request reads no further");
    await answer();
    assert.strictEqual(shown.length, 1);
    await wait(20);
    assert.strictEqual(asked.length, 3, "only the new reading goes on");
    reader.stop();
  });

  // Catches the rows of one runtime shown as another's, which Write and Force would then act on: when the status names
  // another runtime while a read is in flight, that read's answer is not shown, and the reading goes on with the new one.
  test("another target drops the answer in flight and reads the new target", async () => {
    const { reader, asked, shown, answer } = harness();
    const other: ConnectionTarget = { ...CONNECTED, endpoint: "tcp://10.0.0.6:4840" };
    reader.follow(CONNECTED, true);
    await wait(20);
    reader.follow(other, true);
    await wait(20);
    assert.deepStrictEqual(
      asked.map((status) => status.endpoint),
      [CONNECTED.endpoint, other.endpoint],
      "the new target is read at once",
    );
    await answer();
    assert.deepStrictEqual(shown, [], "the old target's answer is not shown");
    await wait(20);
    assert.strictEqual(asked.length, 2, "the old target is read no further");
    await answer();
    assert.strictEqual(shown.length, 1, "the new target's answer is shown");
    assert.strictEqual(reader.target(), other);
    reader.stop();
  });
});
