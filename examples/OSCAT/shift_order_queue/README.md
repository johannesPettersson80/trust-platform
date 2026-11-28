# Shift Order Queue: The Line Pulls Its Next Order

A production line takes its orders from MES planning. They queue in the order they come, and the
line works one at a time and pulls the next one itself as soon as it has none. Run the classic
version, built on OSCAT's `FIFO_16`, and the OOP version, built on the OSCAT OOP library's
`DwordFifo16`, and watch tests in simulated time run a shift and build up a backlog. You learn how
a line pulls work from a queue, what a queue should count, and what carries over when the shift
ends.

## What you learn

- A line that pulls its work starts the oldest waiting order as soon as it has none: when it is
  idle and an order comes, and when it is done with one and another is waiting.
- The queue counts the orders waiting, not the one in progress, and flags a backlog when 8 are
  waiting, so planning sees the line falling behind.
- At the shift's end, the orders that carry over to the next shift are the waiting ones and the one
  in progress. The example `production_queue` builds the same FIFO the other way round: the cell
  asks for its next order.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/shift_order_queue/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/shift_order_queue/non-oop
    PASS [1/2] TEST_PROGRAM::ShiftOrderQueueClassicReturnsFirstOrderFirst (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ShiftOrderQueueClassicRunsAShift (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5195ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block `ClassicShiftOrderQueue`
   takes the rising edges of `NewOrder`, `OrderDone` and `ShiftEnd`. A done order frees the line,
   a new order goes into the FIFO, and then the line pulls:

    ```st
    IF CurrentOrder = DWORD#0 AND NOT Orders.EMPTY THEN
        Orders(DIN := DWORD#0, E := TRUE, RD := TRUE, WD := FALSE, RST := FALSE);
        CurrentOrder := Orders.DOUT;
        WaitingCount := WaitingCount - 1;
    END_IF;
    IF ShiftEndEdge.Q THEN
        CarriedOver := WaitingCount + BOOL_TO_INT(CurrentOrder <> DWORD#0);
    END_IF;
    ```

    Order number 0 means no order. `FIFO_16` reports only empty and full, so the block counts the
    waiting orders itself.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/shift_order_queue/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/shift_order_queue/oop
    PASS [1/8] TEST_PROGRAM::ShiftOrderQueueComponentReturnsFirstOrderFirst (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::ShiftOrderQueuePreservesFifoOrderForMultipleShifts (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::ShiftOrderQueueEmptyAfterReset (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::ShiftOrderQueueRefusesOverflow (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::ShiftOrderQueuePushPopInterleavingKeepsOrder (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::ShiftOrderQueueResetClearsResidualState (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::ShiftOrderQueueRunsAShift (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::ShiftOrderQueueFlagsABacklog (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (7537ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `ShiftOrderQueue` does the same with `Push` and
   `TryPop`; its line pulls with:

    ```st
    IF CurrentValue = DWORD#0 THEN
        IF Orders.TryPop() THEN
            CurrentValue := Orders.Value;
            WaitingValue := WaitingValue - INT#1;
        END_IF;
    END_IF;
    ```

    `Main` calls `Queue.Initialize(BacklogLimit := INT#8)` in its first scan and `Queue.Update` in
    every scan.

5. Read `ShiftOrderQueueRunsAShift` in `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time, one event a cycle: orders `16#3001`, `16#3002` and `16#3003` in cycles 1, 3
   and 5, the line done in cycles 7, 11 and 13, and the shift's end in cycle 9.

## What happened

**The line pulls.** `16#3001` comes in cycle 1 to an idle line and starts at once. `16#3002` and
`16#3003` wait, two orders. The line is done in cycle 7 and pulls `16#3002`. In cycles 11 and 13 it
pulls `16#3003`, then finds nothing and shows 0. The second Try-it pulls only on a done order: the
idle line never starts `16#3001` (12289), and the order it should be working stays counted as
waiting, which brings the backlog on one order early.

**What carries over.** The shift ends in cycle 9 with one order waiting and one in progress, and
two carry over. The first Try-it counts only the waiting one.

**A backlog.** In `ShiftOrderQueueFlagsABacklog`, nine orders come while the line works the first:
eight wait at cycle 17, which reaches the limit, and the backlog clears in cycle 19, when the line
is done and pulls the next.

```mermaid
sequenceDiagram
    participant MES
    participant Q as Queue (ShiftOrderQueue)
    participant L as Line
    MES->>Q: NewOrder (rising edge), OrderId
    Q->>L: CurrentOrder, the oldest waiting, as soon as the line has none
    L->>Q: OrderDone (rising edge)
    Q-->>MES: WaitingCount, Backlog, CarriedOver at ShiftEnd
```

## Try it yourself

- Carry over only the waiting orders: in `non-oop/src/Main.st`, change
  `CarriedOver := WaitingCount + BOOL_TO_INT(CurrentOrder <> DWORD#0);` to
  `CarriedOver := WaitingCount;` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/shift_order_queue/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ShiftOrderQueueClassicRunsAShift src/Tests.st:41 [0ms]
        reason   : ASSERT_EQUAL failed: expected 2, actual 1 (cycle 9, t = T#800ms)
    1 passed, 1 failed, 0 errors (5203ms)
    ```

    The order in progress is forgotten at the handover. Change it back afterwards.
- Pull only when an order is done: in `oop/src/Main.st`, change `IF CurrentValue = DWORD#0 THEN` to
  `IF DoneEdge.Q THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/shift_order_queue/oop
    ```

    ```text
    FAIL [7/8] TEST_PROGRAM::ShiftOrderQueueRunsAShift src/Tests.st:161 [0ms]
        reason   : ASSERT_EQUAL failed: expected 12289, actual 0 (cycle 1, t = T#0s)
    FAIL [8/8] TEST_PROGRAM::ShiftOrderQueueFlagsABacklog src/Tests.st:199 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 15, t = T#1400ms)
    6 passed, 2 failed, 0 errors (7376ms)
    ```

    An idle line waits for a done signal that never comes. Change it back afterwards.
- Give the line a minimum gap between orders, for a changeover of 2 s, and work out in which
  cycle of the first test it pulls `16#3002`.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  queue holds a FIFO and three edge detectors.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: the connection to MES and the line (the programs keep the signals as
  variables), order priorities, and keeping the queue through a power cut.
- When not to use this: a line whose sequence MES sends step by step, or orders that wait more
  than 16 deep.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the queue and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or
  outputs.
