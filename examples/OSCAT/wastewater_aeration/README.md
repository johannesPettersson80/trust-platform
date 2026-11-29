# Wastewater Aeration: Air When the Oxygen Is Low

A wastewater basin's bacteria need dissolved oxygen, and a blower supplies it in pulses when the
oxygen runs low. Run the classic version, which uses OSCAT's `HYST` and `GEN_PULSE`, and the OOP
version, which uses the OSCAT OOP library's `HysteresisSwitch` and `PulseGenerator`, and watch a
test in simulated time take the basin through high, middling and low oxygen. You learn how to
turn a high switch into a demand for air, how a band keeps the demand steady, and how a pulse
generator times intermittent aeration.

## What you learn

- The demand for air is the opposite of high oxygen: the switch is on above 2 mg/l and off below
  1 mg/l, so the demand comes on below 1 mg/l and stays on until the oxygen is back above 2 mg/l.
  This example used to aerate on high oxygen and stop on low.
- Inside the band, between 1 and 2 mg/l, the demand keeps whatever it was, so the blower does not
  start and stop on every small change.
- `GEN_PULSE` runs the blower 2 s on and 3 s off while there is demand, starting with the pause,
  and stops it at once when the demand goes.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/wastewater_aeration/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/wastewater_aeration/non-oop
    PASS [1/2] TEST_PROGRAM::WastewaterAerationClassicGatesPulseWithDemand (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::WastewaterAerationClassicPulsesWhileOxygenIsLow (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5278ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block `ClassicAerationControl`
   works out the demand and runs the pulse:

    ```st
    OxygenHigh(In := DissolvedOxygen, HIGH_LIMIT := REAL#2.0, LOW_LIMIT := REAL#1.0);
    OxygenDemand := NOT OxygenHigh.Q;
    AerationPulse(ENQ := OxygenDemand, PTH := T#2s, PTL := T#3s);
    BlowerCommand := AerationPulse.Q;
    ```

    `HYST` starts with `Q` FALSE, so at a start inside the band the demand is on and the basin is
    aerated until the oxygen passes 2 mg/l.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/wastewater_aeration/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/wastewater_aeration/oop
    PASS [1/7] TEST_PROGRAM::WastewaterAerationOopGatePulseWithDemand (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::WastewaterAerationGatesPulseAcrossDemandTransitions (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::WastewaterAerationDemandStaysLatchedAcrossScans (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::WastewaterAerationExactLimitsLandInWindow (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::WastewaterAerationPulseGeneratorRespondsToEnableTransitions (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::WastewaterAerationDeepLowInitialMeasurementHoldsQFalse (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::WastewaterAerationPulsesWhileOxygenIsLow (src/Tests.st) [1ms]
    7 passed, 0 failed, 0 errors (7977ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `AerationControl` configures its switch, with a
   `RealRange` from 1 to 2 mg/l, and its pulse generator in `Initialize`, and `Update` runs them:

    ```st
    DemandValue := NOT OxygenHigh.Update(MeasuredValue := DissolvedOxygen);
    AerationPulse.SetEnabled(Enabled := DemandValue);
    BlowerValue := AerationPulse.Update();
    ```

    `Main` sets it up in its first scan and passes it the dissolved oxygen in every scan.

5. Read `WastewaterAerationPulsesWhileOxygenIsLow` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time: 2.5 mg/l for 1 s, 1.5 mg/l until 6 s, 0.8 mg/l until 20 s, then 2.2 mg/l.

## What happened

**No air on high oxygen.** At 2.5 mg/l the demand is off, and at 1.5 mg/l it stays off inside the
band. The first Try-it puts the old demand back, the switch's output itself, and the blower runs at
2.5 mg/l: both classic tests fail.

**Pulsed aeration.** At 0.8 mg/l, from cycle 61, the demand comes on and the pulse starts with its
3 s pause: the blower is on from cycle 91, 9 s, to cycle 110, off in cycle 111, and on again from
cycle 141. The second Try-it swaps the times to 3 s on and 2 s off, and the blower is already on at
8.9 s.

**Off at once.** At 2.2 mg/l, in cycle 201, the demand goes and the blower stops in the middle of a
pulse: `GEN_PULSE` clears its output as soon as it is disabled.

**Blocks or components.** The classic block wires `HYST` and `GEN_PULSE`; the OOP component sets
its switch and generator up once and shows the demand and the blower as properties. Its tests
check the switch itself at its limits and the generator's enable.

```mermaid
sequenceDiagram
    participant Main
    participant A as Aeration (AerationControl)
    participant S as OxygenHigh (HysteresisSwitch)
    participant P as AerationPulse (PulseGenerator)
    Main->>A: Update(dissolved oxygen)
    A->>S: Update(oxygen)
    S-->>A: high oxygen: on above 2 mg/l, off below 1 mg/l
    A->>P: SetEnabled(NOT high oxygen)
    P-->>A: 3 s off, 2 s on, while enabled
```

## Try it yourself

- Put the old demand back: in `non-oop/src/Main.st`, change
  `OxygenDemand := NOT OxygenHigh.Q;` to `OxygenDemand := OxygenHigh.Q;` and run the classic tests
  again:

    ```bash
    trust-dev test --project examples/OSCAT/wastewater_aeration/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::WastewaterAerationClassicGatesPulseWithDemand src/Tests.st:10 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE
    FAIL [2/2] TEST_PROGRAM::WastewaterAerationClassicPulsesWhileOxygenIsLow src/Tests.st:41 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 10, t = T#900ms)
    0 passed, 2 failed, 0 errors (5297ms)
    ```

    The basin is aerated at 2.5 mg/l. Change it back afterwards.
- Swap the pulse times: in `oop/src/Main.st`, change
  `AerationPulse.Configure(HighTime := T#2s, LowTime := T#3s);` to
  `AerationPulse.Configure(HighTime := T#3s, LowTime := T#2s);` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/wastewater_aeration/oop
    ```

    ```text
    FAIL [7/7] TEST_PROGRAM::WastewaterAerationPulsesWhileOxygenIsLow src/Tests.st:159 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 90, t = T#8900ms)
    6 passed, 1 failed, 0 errors (7946ms)
    ```

    With a pause of 2 s the first pulse comes at 8 s. Change it back afterwards.
- Give the basin a model: let the oxygen rise by 0.2 mg/l per second while the blower runs and
  fall by 0.1 mg/l per second otherwise, and work out from where the oxygen settles into a cycle
  between the band's limits.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  aeration holds a switch and a pulse generator.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: a real oxygen probe (the programs read a constant), several blowers,
  continuous control of the air flow, and a minimum time between blower starts.
- When not to use this: a plant that controls its air flow continuously against an oxygen
  setpoint, with a PID on variable-speed blowers.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the aeration and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds inputs
  or outputs.
