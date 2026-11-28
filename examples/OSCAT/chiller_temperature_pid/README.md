# Chiller Temperature PID: A Control Loop with OSCAT's PID

A chiller's valve holds its chilled water at 7 °C. Run the classic version, which calls OSCAT's
`CTRL_PID`, and the OOP version, which composes the OSCAT OOP library's `PidController` and
`UnitConverter`, each against the same simulated water loop, and watch the loop settle in a test
that runs in simulated time. You learn what a PI controller does, why a cooling loop needs a
negative gain, and how to test a control loop without a plant.

## What you learn

- A PI controller moves its output by the error (proportional) and by the error's sum over time
  (integral), so it settles where the error is zero: here, at the valve opening that holds the
  water at its setpoint.
- Cooling acts in reverse: OSCAT's controller takes the error as the setpoint minus the
  temperature, so a valve that cools must open as that error turns negative, and the gain is
  negative.
- A test can run a loop for minutes of simulated time in a moment: each cycle advances the PLC's
  clock by 100 ms, and the controller and the simulated loop follow it.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/chiller_temperature_pid/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/chiller_temperature_pid/non-oop
    PASS [1/2] TEST_PROGRAM::ChillerTemperaturePidClassicConvertsAndControls (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ChillerClassicHoldsTheReturnTemperatureAtItsSetpoint (src/Tests.st) [5ms]
    2 passed, 0 failed, 0 errors (5553ms)
    ```

2. Read the classic control, `ChillerTemperatureControl` in `non-oop/src/Main.st`, which `Main`
   calls once per 100 ms scan. It converts the return temperature to kelvin for display, calls
   `CTRL_PID` in automatic with a gain of -8 % per kelvin and an integral time of 20 s, and passes
   the valve command to the simulated loop:

    ```st
    ChillerController(
        ACT := ReturnTemperatureCelsius,
        SET_POINT := REAL#7.0,
    ```

    ```st
        KP := REAL#-8.0,
        TN := REAL#20.0,
        TV := REAL#0.0,
        LL := REAL#0.0,
        LH := REAL#100.0
    );
    ValveCommandPercent := ChillerController.Y;
    Loop(ValvePercent := ValveCommandPercent);
    ```

    `ChillerLoopModel`, at the top of the file, is the simulated loop: the water settles in a 20 s
    lag towards 14 °C with the valve shut and towards 4 °C with it open.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/chiller_temperature_pid/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/chiller_temperature_pid/oop
    PASS [1/7] TEST_PROGRAM::ChillerTemperaturePidOopConvertAndControl (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::ChillerComponentsHandleSequentialReturnTemperatures (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::ChillerConverterRoundTripsAcrossUnits (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::ChillerManualInputClampsToHighLimit (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::ChillerConfigureRejectsInvertedLimits (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::ChillerPidInstancesAreIsolated (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::ChillerPidControllerHoldsTheReturnTemperatureAtItsSetpoint (src/Tests.st) [7ms]
    7 passed, 0 failed, 0 errors (9755ms)
    ```

4. Read the OOP control, `ChillerTemperatureControl` in `oop/src/Main.st`. `Initialize` configures
   the library's controller once, with the same gains and limits; `Update` runs the loop:

    ```st
    ReturnTemperatureCelsiusValue := Loop.ReturnTemperature;
    ReturnTemperatureKelvinValue := Converter.KelvinFromCelsius(Celsius := ReturnTemperatureCelsiusValue);
    ValveCommandPercentValue := Controller.Update(Actual := ReturnTemperatureCelsiusValue, Target := REAL#7.0);
    Loop(ValvePercent := ValveCommandPercentValue);
    ```

    `Main` calls `Initialize` in its first scan and `Update` in every scan.

5. Read `ChillerPidControllerHoldsTheReturnTemperatureAtItsSetpoint` at the end of
   `oop/src/Tests.st`. Its attribute `{attribute 'test_cycle' := 'T#100ms'}` and its call of
   `TEST_FINISHED()` make it run once per 100 ms cycle in simulated time; it calls the same
   `ChillerTemperatureControl` as `Main` and checks, at 120 s, the temperature and the valve.

## What happened

**Where the loop settles.** The water settles at 14 °C less 10 K times the valve's fraction, so
7 °C needs the valve 70 % open: 14 - 10 * 0.7 = 7. The integral keeps moving the valve until the
error is zero, so both tests find 7 °C within 0.1 K and the valve within 1 % of 70 % at 120 s.
With the integral time equal to the loop's 20 s lag, the closed loop is itself a first-order lag,
of 20 / (8 * 0.1) = 25 s, and the 5 K error at the start shrinks to about 0.04 K in 120 s.

**The sign of the gain.** At the start the water is at 12 °C: the error, setpoint minus
temperature, is -5 K, and the gain of -8 % per kelvin turns it into 40 % of valve at once. With a
positive gain the controller would close the valve as the water warms, and the water would end
near 14 °C, as the first Try-it shows.

**Library objects composed.** The OOP version's `ChillerTemperatureControl` holds a
`UnitConverter`, a `PidController` and the loop model, and `Main` sees only `Initialize` and
`Update`. The classic version calls OSCAT's `TEMPERATURE` and `CTRL_PID` with all their inputs in
every call. The first tests of both projects check the controller in manual: at 45 % it gives
45 %, and `ChillerManualInputClampsToHighLimit` shows a manual value above 100 % held at 100 %.

**Set up once.** `Main` configures the OOP controller in its first scan, and the gains and limits
stay; the integral lives in the controller and is cleared only by its `Reset`, which the example
never calls.

```mermaid
sequenceDiagram
    participant Main
    participant C as ChillerTemperatureControl
    participant P as Controller (PidController)
    participant L as Loop (ChillerLoopModel)
    Main->>C: Initialize(), in the first scan
    loop every 100 ms scan
        Main->>C: Update()
        C->>L: ReturnTemperature
        C->>P: Update(Actual, Target := 7.0)
        P-->>C: valve command, 0 to 100 %
        C->>L: ValvePercent
    end
```

## Try it yourself

- Make the classic controller direct acting: in `non-oop/src/Main.st`, change `KP := REAL#-8.0,`
  to `KP := REAL#8.0,` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/chiller_temperature_pid/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ChillerClassicHoldsTheReturnTemperatureAtItsSetpoint src/Tests.st:43 [6ms]
    ```

    The valve closes as the water warms, and at 120 s the water is near 14 °C: the failure's reason
    names the temperature, the cycle and the simulated time. Change it back afterwards.
- Hold the OOP controller in manual at 45 %: in `oop/src/Main.st`, change
  `Controller.Initialize();` to
  `Controller.Initialize(); Controller.SetManual(Manual := TRUE, ManualInput := REAL#45.0);` and run
  the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/chiller_temperature_pid/oop
    ```

    ```text
    FAIL [7/7] TEST_PROGRAM::ChillerPidControllerHoldsTheReturnTemperatureAtItsSetpoint src/Tests.st:188 [7ms]
    ```

    With the valve held at 45 % the water settles at 14 - 10 * 0.45 = 9.5 °C, and the reason shows
    it near 9.5. Change it back afterwards.
- Shorten the integral time to 5 s and watch the valve command in a test that records it every
  second: the loop overshoots before it settles.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests". OSCAT's controllers:
  the [OSCAT library guide](../../../docs/guides/OSCAT_LIBRARY_GUIDE.md).
- What the example leaves out:
    - a chiller: `ChillerLoopModel` is a first-order lag, simulated, with no compressor, no flow and
      no load changes;
    - a ramped setpoint, bumpless transfer between manual and automatic, and an alarm on the
      controller's limits (`PidController.Limited`);
    - more than one loop.
- When not to use this: truST's own control library, `Control.PID`, and the control course teach
  closed-loop control with plant models and Control Studio; this example shows OSCAT's controllers
  in the classic and the OOP form.
- Files: `non-oop/src/Main.st` (the loop model, the control and `Main`) and `non-oop/src/Tests.st`,
  the classic project; `oop/src/Main.st` (the loop model, the control composed of library objects
  and `Main`) and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
