# CIP Wash Skid: The State Pattern

A dairy's cleaning-in-place skid washes a circuit in a fixed sequence: pre-rinse, caustic wash at
70 °C or more, intermediate rinse, acid wash and final rinse until the water's conductivity shows
it clean. Run the classic version, a `CASE` on a state number, and the OOP version, where each step
is a function block of its own, and read how a wash ends, aborts and starts again. You learn the
State pattern in Structured Text, why a step must complete on a new signal, and why an abort waits
for an operator.

## What you learn

- State: each step is a function block behind `ICipState` that decides the next step from the
  inputs, and the controller only performs the change; a new step is a new function block and one
  line in `ResolveState`.
- A finished wash returns to waiting for a start, and an abort, which opens the drain, holds until
  the operator acknowledges it with the emergency stop healthy.
- Commands count on their rising edge: a held start begins one wash, and a stuck step-complete input
  completes one step, not every step in the scans after it.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 20 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cip_wash_state/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/cip_wash_state/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicCipCaseAdvancesThroughSequence (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicCipWashesAgainAndWaitsForAnAcknowledgeAfterAnAbort (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6270ms)
    ```

2. Read the classic controller, `ClassicCipController` in `non-oop/src/Main.st`. Its `Update` holds
   the whole sequence in one `CASE`: 0 idle, 10 pre-rinse, 20 caustic, 30 intermediate rinse, 40
   acid, 50 final rinse, 90 aborted and 100 done. Each step advances on a step completion, the
   caustic wash only at 70 °C or more, the final rinse once the conductivity is below 50 uS, and a
   loss of flow or the emergency stop aborts. A finished wash waits for the next start:

    ```st
    INT#100:
        (* A finished wash waits, as Idle does, for the next start. *)
        IF StartCommand THEN
            TransitionTo(NextId := INT#10);
        END_IF;
    ```

    `Acknowledge` takes an aborted controller back to idle and clears its alarm.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cip_wash_state/oop
    ```

    ```text
    Running 13 ST test(s) in examples/OSCAT/cip_wash_state/oop
    PASS [1/13] TEST_PROGRAM::CipStateObjectsAdvanceThroughSequence (src/Tests.st) [0ms]
    PASS [2/13] TEST_PROGRAM::CipStateObjectsAbortFromActiveStep (src/Tests.st) [0ms]
    PASS [3/13] TEST_PROGRAM::CipScanLoopWithInitGuardProgressesThroughSequence (src/Tests.st) [0ms]
    PASS [4/13] TEST_PROGRAM::CipReinitializingEveryCycleResetsStateMachine (src/Tests.st) [0ms]
    PASS [5/13] TEST_PROGRAM::CipIdleStateBranchesCovered (src/Tests.st) [0ms]
    PASS [6/13] TEST_PROGRAM::CipCausticWashHoldsBelowTemperatureThreshold (src/Tests.st) [0ms]
    PASS [7/13] TEST_PROGRAM::CipFinalRinseHoldsAboveConductivityThreshold (src/Tests.st) [0ms]
    PASS [8/13] TEST_PROGRAM::CipDoneStateStartsTheNextWash (src/Tests.st) [0ms]
    PASS [9/13] TEST_PROGRAM::CipAbortStateWaitsForAnAcknowledge (src/Tests.st) [0ms]
    PASS [10/13] TEST_PROGRAM::CipCycleCountTracksOnlyCompletions (src/Tests.st) [0ms]
    PASS [11/13] TEST_PROGRAM::CipFlowLossAbortsRinseStates (src/Tests.st) [0ms]
    PASS [12/13] TEST_PROGRAM::CipFlowLossAbortsAcidWash (src/Tests.st) [0ms]
    PASS [13/13] TEST_PROGRAM::CipTransitionCountMatchesStateChanges (src/Tests.st) [0ms]
    13 passed, 0 failed, 0 errors (8522ms)
    ```

4. Read the keystone, `CipController.Update` in `oop/src/Main.st`. It asks the current state for
   the next one and performs the change:

    ```st
    NextId := Current.OnExecute(StartCommand := StartCommand, StepComplete := StepComplete, ConductivityUs := ConductivityUs, CausticTempC := CausticTempC, FlowOk := FlowOk, EStopHealthy := EStopHealthy);
    IF NextId <> Current.StateId THEN
        Current.OnExit();
        Current := ResolveState(NextId := NextId);
        Current.OnEnter();
    ```

    `Current` is an `ICipState`; `CausticWashState`, for example, returns 90 on a loss of flow,
    holds below 70 °C and returns 30 on a step completion. After the change the controller counts
    the wash when the new state is done.

5. Read `Main` at the end of `oop/src/Main.st`. It sets the controller up once, passes the rising
   edges of `StartCommand` and `StepComplete`, calls `Acknowledge` on a new press of
   `AcknowledgeCommand`, and drives the outputs from the state: the pump from pre-rinse to final
   rinse, the drain valve while aborted, and the alarm while an abort is unacknowledged.

## What happened

**One function block per step.** The classic `CASE` grows with every step, and every step's
rules sit in one method. In the OOP version each step answers `OnExecute` with the next state's
number, and the controller only exits the old state, resolves the new one and enters it. A recipe
that adds a second caustic wash is a new function block and a line in `ResolveState`.

**The end of a wash.** Done waits as idle does: a new start begins the next wash, and each
completion counts once. OSCAT's counter counts the rising edges of its input, so the controller
gives it "the controller is in done" in every scan; given TRUE only on entering done, it would see
TRUE, TRUE and never count the second wash, as the first Try-it shows.

**An abort waits for the operator.** A loss of flow or the emergency stop aborts: the drain opens
and the alarm comes on, and both stay through a start until the operator acknowledges. With the
emergency stop still unhealthy, the controller aborts again at the next scan.

**One step per signal.** `Main` passes the rising edge of `StepComplete`, so a step-complete input
that sticks completes one step; on its level, a stuck input would run through the caustic wash and
every step after it in consecutive scans.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> PreRinse: start
    PreRinse --> Caustic: step complete
    Caustic --> IntermediateRinse: step complete at 70 °C or more
    IntermediateRinse --> Acid: step complete
    Acid --> FinalRinse: step complete
    FinalRinse --> Done: conductivity below 50 uS
    Done --> PreRinse: start
    PreRinse --> Abort: no flow or emergency stop
    Caustic --> Abort: no flow or emergency stop
    IntermediateRinse --> Abort: no flow or emergency stop
    Acid --> Abort: no flow or emergency stop
    FinalRinse --> Abort: no flow or emergency stop
    Idle --> Abort: emergency stop
    Done --> Abort: emergency stop
    Abort --> Idle: acknowledge
```

## Try it yourself

- Give the classic cycle counter TRUE in every scan: in `non-oop/src/Main.st`, change
  `CycleCounter.Update(Up := CurrentStateValue = INT#100, Down := FALSE);` to
  `CycleCounter.Update(Up := TRUE, Down := FALSE);` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cip_wash_state/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ClassicCipWashesAgainAndWaitsForAnAcknowledgeAfterAnAbort src/Tests.st:36 [0ms]
        reason   : ASSERT_EQUAL failed: expected 2, actual 1
    ```

    The counter's input never falls, so the second wash is not counted. Change it back afterwards.
- Raise the caustic wash's temperature to 80 °C: in `oop/src/Main.st`, change
  `CausticTempC < REAL#70.0` to `CausticTempC < REAL#80.0` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cip_wash_state/oop
    ```

    ```text
    FAIL [1/13] TEST_PROGRAM::CipStateObjectsAdvanceThroughSequence src/Tests.st:9 [0ms]
        reason   : ASSERT_EQUAL failed: expected 30, actual 20
    6 passed, 7 failed, 0 errors (8482ms)
    ```

    The tests wash at 75 °C, so every wash now stays in the caustic step, 20. Change it back
    afterwards.
- Give each step a maximum time: a `TON` in each state that aborts when the step does not complete
  in time, and a test with simulated time (specification 22, "Multi-cycle tests").

## Reference

- Patterns used: [State](../../../docs/guides/oop-concepts-in-st.md#state), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [IMPLEMENTS](../../../docs/guides/oop-concepts-in-st.md#implements),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- What the example leaves out:
    - actions on entering and leaving a step: `OnEnter` and `OnExit` are empty except in idle, and
      `CanAbort`, which each state answers, is not consulted;
    - step timeouts: the steps wait for `StepComplete` from outside;
    - recipes: one fixed sequence; `../pharma_filling_builder_state` builds sequences from recipes;
    - the filtered conductivity: the controller filters it for display, and the final rinse
      compares the raw value.
- When not to use this: a machine with two or three states, or a sequence whose steps all advance
  on the same signal, where a `CASE` is shorter.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interface, the eight states, the controller and `Main`, and `oop/src/Tests.st`, the OOP
  project. The OOP project's `io.toml` declares the conductivity meter as a Modbus RTU slave (41) on
  a loopback device, `loop://cip-conductivity-meter`, and an MQTT broker at `127.0.0.1:1883`, and
  switches the pump off and closes the drain valve in its safe state; its `runtime.toml` exposes `Cip.CurrentStateId`,
  `Cip.TransitionCount`, `Cip.CycleCount` and `Cip.Aborted` over OPC UA.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Cip.StartCommand` | `%IX0.0` | IN |
| `Cip.StepComplete` | `%IX0.1` | IN |
| `Cip.EStopHealthy` | `%IX0.2` | IN |
| `Cip.FlowOk` | `%IX0.3` | IN |
| `Cip.AcknowledgeCommand` | `%IX0.4` | IN |
| `Cip.ConductivityRaw` | `%IW2` | IN |
| `Cip.CausticTempRaw` | `%IW4` | IN |
| `Cip.PumpEnableOut` | `%QX0.0` | OUT |
| `Cip.DrainValveOut` | `%QX0.1` | OUT |
| `Cip.AlarmOut` | `%QX0.2` | OUT |
