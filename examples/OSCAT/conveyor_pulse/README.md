# Conveyor Pulse: A Pulse Generator for a Belt

A conveyor's belt drive is stepped by a pulse train, half a second on and half a second off, while
the conveyor is enabled. Run the classic version, which calls OSCAT's `GEN_PULSE`, and the OOP
version, which uses the OSCAT OOP library's `PulseGenerator`, and watch a test in simulated time
check the pulse train cycle by cycle. You learn how a pulse generator keeps its timing across scans, and why a disabled
generator must switch its output off at once.

## What you learn

- A pulse generator reads the PLC's clock and toggles its output on the first call after the low or
  the high time has passed; it counts the next time from when the change was due, so a late call
  does not shift the pulses after it.
- It starts low when it is enabled, so the first pulse comes one low time after the enable.
- Disabling it forces the output FALSE at once, in the middle of a pulse too, and enabling it
  again starts a new train.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/conveyor_pulse/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/conveyor_pulse/non-oop
    PASS [1/2] TEST_PROGRAM::ConveyorPulseClassicRemainsLowWhenDisabled (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ConveyorPulseClassicRunsHalfASecondOnAndOff (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5186ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. It calls the generator in every scan:

    ```st
    BeltPulse(ENQ := ConveyorEnabled, PTH := T#500ms, PTL := T#500ms);
    PulseCommand := BeltPulse.Q;
    ```

    `ENQ` enables it, `PTH` is the high time and `PTL` the low time. `ConveyorEnabled` is FALSE in
    the program, so `PulseCommand` stays FALSE until something enables the conveyor.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/conveyor_pulse/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/conveyor_pulse/oop
    PASS [1/8] TEST_PROGRAM::ConveyorPulseComponentMatchesClassicDisabledState (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::ConveyorPulseRespondsToEnableTransitions (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::ConveyorPulseInitializeIsIdempotent (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::ConveyorPulseConfigureOverwritesTimes (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::ConveyorPulseResetClearsRunState (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::ConveyorPulseMultiInstanceIsolation (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::ConveyorPulseSnapshotReportsLifecycle (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::ConveyorPulseRunsHalfASecondOnAndOff (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (7107ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It configures the times, passes the enable and reads
   the output:

    ```st
    BeltPulse.Initialize();
    BeltPulse.Configure(HighTime := T#500ms, LowTime := T#500ms);
    BeltPulse.SetEnabled(Enabled := ConveyorEnabled);
    PulseCommand := BeltPulse.Update();
    ```

    `PulseGenerator` calls `GEN_PULSE` in `Update`; `Initialize` and `Configure` keep its running
    state, so calling them in every scan does no harm. A disable, or `Reset`, stops the train.

5. Read `ConveyorPulseRunsHalfASecondOnAndOff` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time; it enables the generator for 17 cycles and checks the output in each of 25.

## What happened

**Timing from the clock.** In the first enabled cycle the generator notes the time and starts low.
At 500 ms its low time has passed and it goes high; at 1 s its high time has passed and it goes low.
With 100 ms cycles the output is TRUE in cycles 6 to 10 and 16 to 17, the cycles for which
(cycle - 1) / 5 in whole numbers is odd: the test checks exactly that.

**Off at once.** At cycle 18, 1.7 s, the conveyor is disabled in the middle of the second pulse,
and the output is FALSE in that cycle and in every one after it, as the second Try-it shows when
the generator is never disabled. A belt must not take another step after its conveyor stops.

**Blocks or components.** The classic program calls `GEN_PULSE` with all its inputs; the
component takes its times through `Configure` and its enable through `SetEnabled`, and a second
belt is a second instance, as `ConveyorPulseMultiInstanceIsolation` shows.

```mermaid
sequenceDiagram
    participant Main
    participant P as BeltPulse (PulseGenerator)
    participant G as GEN_PULSE
    Main->>P: SetEnabled(ConveyorEnabled)
    Main->>P: Update()
    P->>G: ENQ, PTH := 500 ms, PTL := 500 ms
    G-->>P: Q toggles when the low or the high time has passed
    P-->>Main: the pulse command
```

## Try it yourself

- Run the classic test's generator at 300 ms each way: in `non-oop/src/Tests.st`, change
  `RunPulse(ENQ := Cycle <= 17, PTH := T#500ms, PTL := T#500ms);` to
  `RunPulse(ENQ := Cycle <= 17, PTH := T#300ms, PTL := T#300ms);` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/conveyor_pulse/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ConveyorPulseClassicRunsHalfASecondOnAndOff src/Tests.st:26 [0ms]
        reason   : ASSERT_EQUAL failed: expected FALSE, actual TRUE (cycle 4, t = T#300ms)
    1 passed, 1 failed, 0 errors (5179ms)
    ```

    The first pulse now comes at 300 ms, in cycle 4. Change it back afterwards.
- Never disable the OOP test's generator: in `oop/src/Tests.st`, change
  `BeltPulse.SetEnabled(Enabled := Cycle <= 17);` to `BeltPulse.SetEnabled(Enabled := TRUE);` and
  run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/conveyor_pulse/oop
    ```

    ```text
    FAIL [8/8] TEST_PROGRAM::ConveyorPulseRunsHalfASecondOnAndOff src/Tests.st:190 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 18, t = T#1700ms)
    7 passed, 1 failed, 0 errors (7105ms)
    ```

    The pulse goes on where the stopped conveyor needs it off. Change it back afterwards.
- Give the belt a short step and a long pause, 200 ms on and 800 ms off, and work out from the
  generator's rule in which cycles its output is TRUE before you write the test.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: an input that enables the conveyor (the program keeps it FALSE), a
  belt drive, and a count of the steps.
- When not to use this: one belt with constant times, where the classic call is shorter; the
  component earns its cost when several belts share the same handling.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
