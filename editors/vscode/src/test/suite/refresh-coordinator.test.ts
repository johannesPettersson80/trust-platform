import * as assert from "assert";

import { LatestRefreshCoordinator } from "../../refreshCoordinator";

// GitHub issue 95: the readers of a runtime take turns, and of the refreshes that wait only the newest runs.
suite("Refresh coordinator", () => {
  test("commits slow active work and coalesces pending refreshes", async () => {
    const coordinator = new LatestRefreshCoordinator();
    let releaseFirst: (() => void) | undefined;
    const firstGate = new Promise<void>((resolve) => {
      releaseFirst = resolve;
    });
    let active = 0;
    let maxActive = 0;
    const committed: number[] = [];

    const first = coordinator.request(async (context) => {
      active += 1;
      maxActive = Math.max(maxActive, active);
      await firstGate;
      if (context.isCurrent()) {
        committed.push(1);
      }
      active -= 1;
    });
    const second = coordinator.request(async (context) => {
      active += 1;
      maxActive = Math.max(maxActive, active);
      if (context.isCurrent()) {
        committed.push(2);
      }
      active -= 1;
    });
    const third = coordinator.request(async (context) => {
      active += 1;
      maxActive = Math.max(maxActive, active);
      if (context.isCurrent()) {
        committed.push(3);
      }
      active -= 1;
    });

    releaseFirst?.();
    await Promise.all([first, second, third]);

    assert.strictEqual(maxActive, 1, "refresh work must never overlap");
    assert.deepStrictEqual(
      committed,
      [1, 3],
      "slow active work must commit once and only the newest queued snapshot may follow",
    );
  });

  test("a refresh requested at drain completion is not stranded", async () => {
    const coordinator = new LatestRefreshCoordinator();
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const ran: string[] = [];

    void coordinator.request(async () => {
      await gate;
      ran.push("first");
    });
    // Register after request(): this lands a request between the old drain
    // promise resolving and its external finalizer clearing the running marker.
    void gate.then(() =>
      queueMicrotask(() => {
        void coordinator.request(async () => {
          ran.push("second");
        });
      })
    );

    release();
    await new Promise<void>((resolve) => setTimeout(resolve, 0));

    assert.deepStrictEqual(ran, ["first", "second"]);
  });
});
