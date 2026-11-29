# Booster Commissioning: Decorators for a Simulated Signal and a Loopback Output

A water booster pump skid is being commissioned: the engineer must prove the controller before the
real pressure transmitter is piped in and before the pump's drive is wired. Run the classic version
and the OOP version of the booster cell and read how the OOP version wraps the pressure source in a
simulation decorator and the pump in a loopback decorator, so that the same control code runs
against the plant or the rig. You learn the Decorator pattern in Structured Text, and why a loopback
must hold the real output in its safe state.

## What you learn

- Decorator: an object that implements the same interface as the one it wraps, `ISignalSource` or
  `IPump`, and adds behaviour, a simulated value or a loopback, while the code that uses it does not
  change.
- The control code reads `Pressure.Value` and calls `Pump.Run` or `Pump.Stop` through the interfaces,
  and two inputs, `CommissioningMode` and `LoopbackOnly`, switch the rig on and off.
- A loopback keeps the real pump stopped: one that runs when loopback starts is stopped, as no later
  stop would reach it.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/booster_commissioning_decorator/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/booster_commissioning_decorator/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicCommissioningUsesInlineBranches (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicLoopbackStopsARunningRealPump (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6364ms)
    ```

2. Read the classic cell, `ClassicCommissioningBooster` in `non-oop/src/Main.st`. Its `Update`
   chooses the simulated sine or the real pressure, commands 50 % below the setpoint and 0 above it,
   and lets the real pump run only outside loopback:

    ```st
    IF CommissioningMode THEN
        PressureValue := SineGen.Update();
    ELSE
        PressureValue := RealPressureBar;
    END_IF;
    ```

    ```st
    RealPumpRunningValue := (NOT LoopbackOnly) AND (LastCommandedSpeedValue > REAL#0.0);
    ```

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/booster_commissioning_decorator/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/booster_commissioning_decorator/oop
    PASS [1/8] TEST_PROGRAM::CommissioningPressureDecoratorSubstitutesSimulation (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::CommissioningOutputDriverLoopbackDoesNotRunRealPump (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::CommissioningCellSwitchesBetweenSimAndLiveOnSameInstance (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::RealPressureSourceReturnsConfiguredValue (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::SimulatedPressureDecoratorForwardsRealWhenSimOff (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::RealPumpDriveTracksRunStop (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::CommissioningCellControlBoundary (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::CommissioningLoopbackStopsARunningRealPump (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (8208ms)
    ```

4. Read the keystone, `BoosterCommissioningCell.Update` in `oop/src/Main.st`. The control code sees
   only the interfaces:

    ```st
    RealPressure.Configure(PressureBar := RealPressureBar, QualityCode := BYTE#2);
    PressureDecorator.SetSimulation(Enabled := CommissioningMode);
    PumpDecorator.SetLoopback(Enabled := LoopbackOnly);
    Pressure.Update();
    IF Pressure.Value < PressureSetpoint THEN
        SpeedCommand := REAL#50.0;
        Pump.Run(SpeedReference := SpeedCommand);
    ELSE
        Pump.Stop();
    END_IF;
    ```

    `Pressure` is the `SimulatedPressureDecorator`, which returns its sine around 4.5 bar while
    simulation is on and the real source's value otherwise; `Pump` is the
    `CommissioningOutputDriver`, which passes `Run` and `Stop` to the real drive only outside
    loopback.

5. Read `CommissioningLoopbackStopsARunningRealPump` in `oop/src/Tests.st`. The real pump runs at
   60 % live; when loopback starts it stops, and a `Run` in loopback leaves it stopped while the
   driver reports the commanded speed as its own.

## What happened

**The same loop on the rig and on the plant.** The line `IF Pressure.Value < PressureSetpoint` does
not know whether the value comes from the transmitter or from the sine. `Initialize` wires the
decorators around the real source and the real drive once, in the first scan, and the two inputs
choose what each decorator does. The classic version asks `CommissioningMode` and `LoopbackOnly` in
its control body, and each new simulated signal adds such a question to it.

**Loopback holds the real output.** In loopback, `Run` and `Stop` change only what the driver
reports, so a real pump that ran when loopback started would never get its stop: commissioning would
leave it running. `SetLoopback` stops it when loopback starts, and the classic version computes the
real pump's state from both inputs in every scan. That is the safe state of the output while the rig
drives the logic.

**Simulated time.** The sine comes from OSCAT's `GEN_SIN`, which follows the PLC's clock: its value
depends on when it is read, so the classic test in commissioning mode only checks that the command
is 0 or 50 % and that the real pump stays stopped, and the second classic test drives the live path
with fixed pressures.

```mermaid
sequenceDiagram
    participant Main
    participant C as BoosterCommissioningCell
    participant P as Pressure (SimulatedPressureDecorator)
    participant D as Pump (CommissioningOutputDriver)
    participant R as RealPump (RealPumpDrive)
    Main->>C: Update(RealPressureBar, CommissioningMode, LoopbackOnly, Setpoint)
    C->>P: SetSimulation(CommissioningMode)
    C->>D: SetLoopback(LoopbackOnly)
    Note over D,R: loopback starting stops the real pump
    C->>P: Update()
    alt Pressure.Value below the setpoint
        C->>D: Run(50)
        D->>R: Run(50), only outside loopback
    else
        C->>D: Stop()
        D->>R: Stop(), only outside loopback
    end
```

## Try it yourself

- Let loopback leave the real pump as it was: in `oop/src/Main.st`, change
  `IF Enabled AND (NOT LoopbackOnlyValue) THEN` to `IF FALSE THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/booster_commissioning_decorator/oop
    ```

    ```text
    FAIL [8/8] TEST_PROGRAM::CommissioningLoopbackStopsARunningRealPump src/Tests.st:137 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE
    7 passed, 1 failed, 0 errors (8196ms)
    ```

    The real pump keeps running after loopback starts. Change it back afterwards.
- Add a second simulated signal: a flow transmitter behind its own `ISignalSource` decorator, with
  a test that the control code reads it unchanged.
- Fade from the simulated value to the real one over a few seconds when `CommissioningMode` falls,
  instead of jumping, and test the fade's first and last value.

## Reference

- Patterns used: [Decorator](../../../docs/guides/oop-concepts-in-st.md#decorator), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [IMPLEMENTS](../../../docs/guides/oop-concepts-in-st.md#implements),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- What the example leaves out: a bumpless transfer between the simulated and the real value, the
  drive's status word (the loopback only echoes the command), and chains of decorators on one
  interface.
- When not to use this: commissioning done with a separate test project, a signal source that is
  already an abstraction a server can stub, or a plant that is always simulated.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interfaces, the real source and drive, the two decorators, the cell and `Main`, and
  `oop/src/Tests.st`, the OOP project. The OOP project's `io.toml` declares its drive as a Modbus RTU
  slave (71) on a loopback device, `loop://booster-vfd-commissioning`, so it runs without hardware;
  its safe state sets the pump's speed reference to 0 and the test lamp off.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Cell.CommissioningMode` | `%IX0.0` | IN |
| `Cell.LoopbackOnly` | `%IX0.1` | IN |
| `Cell.RealPressureRaw` | `%IW2` | IN |
| `Cell.PumpSpeedRaw` | `%QW2` | OUT |
| `Cell.TestLampOut` | `%QX0.0` | OUT |
