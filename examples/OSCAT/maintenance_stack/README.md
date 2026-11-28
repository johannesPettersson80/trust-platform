# Maintenance Stack: A Work-Order Desk, Newest First

A maintenance team logs work orders as they come in and services the most recent one first. Run
the classic version, a desk built on OSCAT's `STACK_16`, and the OOP version, a desk built on the
OSCAT OOP library's `DwordStack16`, and watch tests in simulated time take the desk through a shift
and fill it up. You learn how a stack hands out the newest entry first, why buttons are read on
their rising edge, and what a full stack does with one more work order.

## What you learn

- A stack is last in, first out: of the work orders waiting, the one logged last is handed out
  first.
- A button held for several scans must log one work order, not one per scan: the desk reacts to
  the rising edge of its inputs.
- A stack of 16 refuses a 17th entry; the desk reports the refusal until the next work order that
  fits, and taking one out makes room.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/maintenance_stack/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/maintenance_stack/non-oop
    PASS [1/2] TEST_PROGRAM::MaintenanceStackClassicReturnsNewestWorkOrderFirst (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::MaintenanceStackClassicHandsOutTheNewestWorkOrder (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5366ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block `ClassicWorkOrderDesk`
   empties the stack in its first call, takes the rising edges of `NewWorkOrder` and `TakeNext`
   with `R_TRIG`, and calls the stack once a scan:

    ```st
    WorkStack(DIN := WorkOrderId, E := TRUE, RD := TakeEdge.Q, WD := NewEdge.Q, RST := FALSE);
    ```

    On a take it hands out `DOUT`, or 0 when nothing was waiting; on a new work order it reports
    a refusal when the stack was full. `Main` passes the buttons and shows the current work order
    and whether work is waiting.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/maintenance_stack/oop
    ```

    ```text
    Running 9 ST test(s) in examples/OSCAT/maintenance_stack/oop
    PASS [1/9] TEST_PROGRAM::MaintenanceStackComponentReturnsNewestWorkOrderFirst (src/Tests.st) [0ms]
    PASS [2/9] TEST_PROGRAM::MaintenanceStackPreservesLifoOrderAcrossOperations (src/Tests.st) [0ms]
    PASS [3/9] TEST_PROGRAM::MaintenanceStackTryPopOnEmptyReturnsFalse (src/Tests.st) [0ms]
    PASS [4/9] TEST_PROGRAM::MaintenanceStackRespectsCapacityBoundary (src/Tests.st) [0ms]
    PASS [5/9] TEST_PROGRAM::MaintenanceStackResetClearsAllPriorItems (src/Tests.st) [0ms]
    PASS [6/9] TEST_PROGRAM::MaintenanceStackInterleavedPushPopCyclesAreClean (src/Tests.st) [0ms]
    PASS [7/9] TEST_PROGRAM::MaintenanceStackZeroValuePushRoundTrips (src/Tests.st) [0ms]
    PASS [8/9] TEST_PROGRAM::MaintenanceStackHandsOutTheNewestWorkOrder (src/Tests.st) [0ms]
    PASS [9/9] TEST_PROGRAM::MaintenanceStackRefusesASeventeenthWorkOrder (src/Tests.st) [0ms]
    9 passed, 0 failed, 0 errors (7447ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `WorkOrderDesk` holds a `DwordStack16` and two
   `R_TRIG`s; `Main` calls `Desk.Initialize` in its first scan and `Desk.Update` in every scan:

    ```st
    IF TakeEdge.Q THEN
        IF WorkStack.TryPop() THEN
            CurrentValue := WorkStack.Value;
        ELSE
            CurrentValue := DWORD#0;
        END_IF;
    END_IF;
    IF NewEdge.Q THEN
        RefusedValue := NOT WorkStack.Push(Value := WorkOrderId);
    END_IF;
    ```

    `TryPop` returns FALSE on an empty stack and `Push` returns FALSE on a full one, so the desk
    learns both from the calls themselves.

5. Read `MaintenanceStackHandsOutTheNewestWorkOrder` in `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time, one event a cycle: work order `16#2001` in cycle 1, its button still pressed in
   cycle 2, `16#2002` in cycle 4, and takes in cycles 6, 8 and 10.

## What happened

**Newest first.** The two work orders go onto the stack in the order they come; the take in
cycle 6 hands out `16#2002`, the one in cycle 8 `16#2001`, and the one in cycle 10 finds nothing
and hands out 0. Work is waiting until cycle 8 and not after.

**One work order per press.** The button of `16#2001` is still pressed in cycle 2, and the desk
logs it once, on the rising edge. The first Try-it reads the button's level instead, and a second
`16#2001` is still waiting after cycle 8. A technician's button or an HMI command is pressed for
many scans; only its edge is an event.

**A full desk.** In `MaintenanceStackRefusesASeventeenthWorkOrder`, orders 1 to 16 fill the
stack, order 17 is refused, and the take in cycle 35 hands out order 16, the newest stored, and
makes room for order 19. The second Try-it drops what `Push` returns, and the refusal goes
unreported.

**Blocks or components.** The classic desk drives `STACK_16`'s inputs, `RD` and `WD`, and reads
`EMPTY` and `FULL` around the call; the OOP desk calls `TryPop` and `Push` and reads their results.
A second desk, for another area, is a second instance in either.

```mermaid
sequenceDiagram
    participant Main
    participant D as Desk (WorkOrderDesk)
    participant S as WorkStack (DwordStack16)
    Main->>D: Update(NewWorkOrder, WorkOrderId, TakeNext)
    D->>S: TryPop(), on the rising edge of TakeNext
    S-->>D: the newest work order, or FALSE when empty
    D->>S: Push(WorkOrderId), on the rising edge of NewWorkOrder
    S-->>D: FALSE when full
```

## Try it yourself

- Log a work order for every scan its button is held: in `non-oop/src/Main.st`, change
  `WD := NewEdge.Q` to `WD := NewWorkOrder` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/maintenance_stack/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::MaintenanceStackClassicHandsOutTheNewestWorkOrder src/Tests.st:37 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 8, t = T#700ms)
    1 passed, 1 failed, 0 errors (5156ms)
    ```

    The button of `16#2001` was pressed for two scans, and a second copy is still waiting. Change
    it back afterwards.
- Ignore what `Push` returns: in `oop/src/Main.st`, change
  `RefusedValue := NOT WorkStack.Push(Value := WorkOrderId);` to
  `WorkStack.Push(Value := WorkOrderId);` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/maintenance_stack/oop
    ```

    ```text
    FAIL [9/9] TEST_PROGRAM::MaintenanceStackRefusesASeventeenthWorkOrder src/Tests.st:236 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 33, t = T#3200ms)
    8 passed, 1 failed, 0 errors (7438ms)
    ```

    The seventeenth work order is lost without a word. Change it back afterwards.
- Serve the oldest work order first instead: build the desk on the library's `DwordFifo32`, and
  work out which orders the takes in cycles 6, 8 and 10 hand out before you change the test.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  desk holds a stack and two edge detectors.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: inputs bound to an HMI or a field bus (the programs keep the
  buttons as variables), a display of the waiting orders, priorities, and keeping the orders
  through a power cut.
- When not to use this: work orders that must be served in the order they come, which want a
  FIFO, or a list that may grow beyond a fixed size.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the desk and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or
  outputs.
