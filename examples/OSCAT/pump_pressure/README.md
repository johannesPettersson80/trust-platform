# Pump Pressure: A PID Holds a Booster's Pressure

A booster pump holds a water main's pressure at 8 bar by its speed, and an alarm warns when the
pressure climbs above 10 bar. Run the classic version, which wires OSCAT's `CTRL_PID` and `HYST`,
and the OOP version, which uses the OSCAT OOP library's `PidController` and `HysteresisSwitch`, and
watch a test in simulated time start the pump on a simulated line and settle it. You learn what a
PID in automatic does that one in manual cannot, how to work out where a loop settles, and why the
alarm band decides when the alarm clears.

## What you learn

- In automatic, the controller's integral moves the pump's speed until the pressure is at the
  setpoint; in manual it holds a fixed speed, whatever the pressure.
- Where the loop settles follows from the plant alone: the simulated line gives 12 bar at full
  speed, so 8 bar needs 66.7 %, and the integral finds it.
- The alarm goes on above 10 bar and off below 3 bar: a pressure that returns to 8 bar after an
  excursion keeps it on until the line is relieved.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/pump_pressure/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/pump_pressure/non-oop
    PASS [1/2] TEST_PROGRAM::PumpPressureClassicControlsAndRaisesAlarm (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::PumpPressureClassicHoldsTheSetpoint (src/Tests.st) [3ms]
    2 passed, 0 failed, 0 errors (5588ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `PumpPressureModel` is the simulated line:

    ```st
    Settled := REAL#12.0 * LIMIT(REAL#0.0, SpeedPercent, REAL#100.0) / REAL#100.0;
    PressureBar := PressureBar + (Settled - PressureBar) * REAL#0.1 / REAL#2.0;
    ```

    Called once per 100 ms scan, it moves the pressure a twentieth of the way to 12 bar times the
    speed: a first-order lag of 2 s. `ClassicPumpPressureControl` reads the line's pressure, runs
    `CTRL_PID` in automatic (`MAN := FALSE`, `KP := 1.5`, `TN := 1.0`, limits 0 to 100 %) towards
    `TargetBar`, runs `HYST` with 10 and 3 bar, and gives the line the new speed.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/pump_pressure/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/pump_pressure/oop
    PASS [1/7] TEST_PROGRAM::PumpPressureOopComposeControllerAndAlarm (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::PumpPressureAlarmRespondsToReadingTransitions (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::PumpPressureControllerManualModeOutputsManualInput (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::PumpPressureControllerRejectsInvertedLimits (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::PumpPressureTwoPumpsAreIndependent (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::PumpPressureControllerSaturatesAtHighLimit (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::PumpPressureHoldsTheSetpoint (src/Tests.st) [3ms]
    7 passed, 0 failed, 0 errors (9341ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `PumpPressureControl` configures the controller and the
   switch in `Initialize`, and `Update` runs the loop:

    ```st
    PressureValue := Line.PressureBar;
    CommandValue := PressureController.Update(Actual := PressureValue, Target := TargetBar);
    AlarmValue := PressureAlarm.Update(MeasuredValue := PressureValue);
    Line(SpeedPercent := CommandValue);
    ```

    `Main` calls `Initialize` in its first scan and `Update` in every scan, with a target of
    8 bar.

5. Read `PumpPressureHoldsTheSetpoint` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs the loop for 600 cycles,
   60 s of simulated time, from 0 bar, and remembers whether the alarm was ever on.

## What happened

**The loop settles where the plant says.** At 8 bar the line needs 8 / 12 of full speed, 66.7 %,
and only there does the pressure stop moving; the integral keeps changing the speed until the
error is gone. The test finds 8 bar within 0.1 and 66.7 % within 1 after 60 s. With the line's gain
of 0.12 bar per % and its lag of 2 s, this controller brings the pressure up without overshoot in
about 30 s, worked out from the controller's and the line's equations, apart from the program,
before the test was written.

**Manual is not control.** This example used to run the controller in manual at 60 %, against a
pressure that never moved. The first Try-it puts it back in manual, where it gives its manual
input, 0 %, and the pressure stays at 0 bar.

**The alarm band.** The alarm stays off all the way up to 8 bar. The second Try-it sets the target
to 11 bar: the pressure passes 10 bar and the alarm comes on. It would stay on with the target
back at 8 bar, because it clears only below 3 bar; a low limit of 9 bar would clear it on the way
back.

**Blocks or components.** The classic control wires `CTRL_PID` and `HYST` with all their inputs in
every call. The OOP control configures its components once, through `Configure` and `SetLimits`,
which check what they are given: `PumpPressureControllerRejectsInvertedLimits` shows the
controller refusing a high limit below the low one.

```mermaid
sequenceDiagram
    participant Main
    participant C as Control (PumpPressureControl)
    participant P as PressureController (PidController)
    participant L as Line (PumpPressureModel)
    Main->>C: Update(TargetBar := 8 bar)
    C->>P: Update(the line's pressure, 8 bar)
    P-->>C: the pump's speed
    C->>L: the speed
    L-->>C: next scan's pressure
```

## Try it yourself

- Put the classic controller back in manual: in `non-oop/src/Main.st`, change `MAN := FALSE,` to
  `MAN := TRUE,` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/pump_pressure/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::PumpPressureClassicHoldsTheSetpoint src/Tests.st:47 [3ms]
        reason   : ASSERT_NEAR failed: expected 8, actual 0, delta 0.10000000149011612, diff 8 (cycle 600, t = T#59900ms)
    1 passed, 1 failed, 0 errors (5606ms)
    ```

    In manual the controller gives its manual input, 0 %, and the pump stands still. Change it back
    afterwards.
- Ask the OOP loop for 11 bar: in `oop/src/Tests.st`, change
  `Control.Update(TargetBar := REAL#8.0);` to `Control.Update(TargetBar := REAL#11.0);` and run the
  OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/pump_pressure/oop
    ```

    ```text
    FAIL [7/7] TEST_PROGRAM::PumpPressureHoldsTheSetpoint src/Tests.st:272 [4ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 600, t = T#59900ms)
    6 passed, 1 failed, 0 errors (9310ms)
    ```

    On its way to 11 bar the pressure passes 10 bar, and the alarm comes on. Change it back
    afterwards.
- Give the line a demand: let the pressure fall by 2 bar from 30 s on, as if a valve downstream
  opened, and work out the pump's new speed before you check it.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  control holds a controller, a switch and the simulated line.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: a real pressure input and a speed output (the line is a model in
  the program), a minimum speed and dry-run protection for the pump, a delay on the alarm, and a
  bumpless switch between manual and automatic.
- When not to use this: a pump that runs at fixed speed against a pressure switch, where on and
  off are enough.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the line, the control and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds
  inputs or outputs. The line is a simulation, not a pump.
