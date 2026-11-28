# Production Queue: Orders Started in the Order They Come

Planning releases production orders to a cell, and the cell starts them in the order they were
released. Run the classic version, an order queue built on OSCAT's `FIFO_16`, and the OOP version,
built on the OSCAT OOP library's `DwordFifo16`, and watch tests in simulated time take the queue
through a shift and fill it up. You learn how a FIFO keeps the order of its entries, why buttons
are read on their rising edge, and what the cell must show when nothing is waiting.

## What you learn

- A FIFO is first in, first out: of the orders waiting, the one released first starts first. The
  example `maintenance_stack` builds the same desk on a stack, newest first.
- A release button held for several scans must queue one order, not one per scan: the queue
  reacts to the rising edge of its inputs.
- When the cell asks for the next order and none is waiting, it must get none, 0, and not the
  order it already ran; a FIFO of 16 refuses a 17th order and says so.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/production_queue/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/production_queue/non-oop
    PASS [1/2] TEST_PROGRAM::ProductionQueueClassicPushesAndPopsOrderId (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ProductionQueueClassicStartsTheOldestOrder (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5138ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block `ClassicOrderQueue` empties
   the FIFO in its first call, takes the rising edges of `ReleaseOrder` and `StartNext` with
   `R_TRIG`, and calls the FIFO once a scan:

    ```st
    Orders(DIN := OrderId, E := TRUE, RD := StartEdge.Q, WD := ReleaseEdge.Q, RST := FALSE);
    ```

    On a start it shows `DOUT` as the current order, or 0 when nothing was waiting; on a release it
    reports a refusal when the FIFO was full. `Main` passes the buttons and shows the current order
    and whether orders are waiting.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/production_queue/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/production_queue/oop
    PASS [1/8] TEST_PROGRAM::ProductionQueueComponentPushesAndPopsOrderId (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::ProductionQueuePreservesFifoOrderAcrossOperations (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::ProductionQueueTryPopOnEmptyReturnsFalse (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::ProductionQueuePushReturnsFalseWhenFull (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::ProductionQueueTwoQueuesAreIndependent (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::ProductionQueueResetClearsState (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::ProductionQueueStartsTheOldestOrder (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::ProductionQueueRefusesASeventeenthOrder (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (7512ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `OrderQueue` holds a `DwordFifo16` and two `R_TRIG`s;
   `Main` calls `Queue.Initialize` in its first scan and `Queue.Update` in every scan:

    ```st
    IF StartEdge.Q THEN
        IF Orders.TryPop() THEN
            CurrentValue := Orders.Value;
        ELSE
            CurrentValue := DWORD#0; (* nothing waiting *)
        END_IF;
    END_IF;
    IF ReleaseEdge.Q THEN
        RefusedValue := NOT Orders.Push(Value := OrderId);
    END_IF;
    ```

5. Read `ProductionQueueStartsTheOldestOrder` in `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time, one event a cycle: order `16#1001` in cycle 1, its button still pressed in
   cycle 2, `16#1002` in cycle 4, and starts in cycles 6, 8 and 10.

## What happened

**Oldest first.** The two orders go into the FIFO in the order they come; the start in cycle 6
takes `16#1001`, the one in cycle 8 `16#1002`, and the one in cycle 10 finds nothing and shows 0.
Orders are waiting until cycle 8 and not after.

**One order per press.** The button of `16#1001` is still pressed in cycle 2, and the queue takes
the order once, on the rising edge. The first Try-it queues on the button's level instead, and the
start in cycle 8 takes a second copy of `16#1001` (4097) where `16#1002` (4098) was due: the
test's messages show the order numbers in decimal.

**Nothing waiting is nothing.** The second Try-it keeps the last order when the FIFO is empty, and
the start in cycle 10 shows `16#1002` again (4098), an order the cell already ran.

**A full queue.** In `ProductionQueueRefusesASeventeenthOrder`, orders 1 to 16 fill the FIFO,
order 17 is refused, and the start in cycle 35 takes order 1, the oldest, which makes room for
order 19.

```mermaid
sequenceDiagram
    participant Main
    participant Q as Queue (OrderQueue)
    participant F as Orders (DwordFifo16)
    Main->>Q: Update(ReleaseOrder, OrderId, StartNext)
    Q->>F: TryPop(), on the rising edge of StartNext
    F-->>Q: the oldest order, or FALSE when empty
    Q->>F: Push(OrderId), on the rising edge of ReleaseOrder
    F-->>Q: FALSE when full
```

## Try it yourself

- Queue an order for every scan its button is held: in `non-oop/src/Main.st`, change
  `WD := ReleaseEdge.Q` to `WD := ReleaseOrder` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/production_queue/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ProductionQueueClassicStartsTheOldestOrder src/Tests.st:35 [0ms]
        reason   : ASSERT_EQUAL failed: expected 4098, actual 4097 (cycle 8, t = T#700ms)
    1 passed, 1 failed, 0 errors (5280ms)
    ```

    The button of `16#1001` was pressed for two scans, and the cell would make the order twice.
    Change it back afterwards.
- Keep the last order when nothing is waiting: in `oop/src/Main.st`, change
  `CurrentValue := DWORD#0; (* nothing waiting *)` to
  `CurrentValue := CurrentValue; (* nothing waiting *)` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/production_queue/oop
    ```

    ```text
    FAIL [7/8] TEST_PROGRAM::ProductionQueueStartsTheOldestOrder src/Tests.st:203 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0, actual 4098 (cycle 10, t = T#900ms)
    7 passed, 1 failed, 0 errors (7503ms)
    ```

    The cell would start `16#1002` a second time. Change it back afterwards.
- Give a rush order a way to the front: a second FIFO for rush orders that the cell empties first,
  and work out the starting order for two normal orders and one rush order released between them.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  queue holds a FIFO and two edge detectors.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: inputs bound to the planning system or an HMI (the programs keep
  them as variables), a display of the waiting orders, a running order's completion, and keeping
  the queue through a power cut.
- When not to use this: orders whose sequence is planned elsewhere and only executed here, or a
  queue that may grow beyond a fixed size.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the queue and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or
  outputs.
