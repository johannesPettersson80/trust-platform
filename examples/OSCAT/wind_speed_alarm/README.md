# Wind Speed Alarm: A Band That Outlasts the Gust

Outdoor equipment, a tower crane or a rooftop hoist, must stop when the wind gets strong, and must
not start again just because a gust has passed. Run the classic version, which uses OSCAT's
`MS_TO_BFT` and `HYST`, and the OOP version, which uses the OSCAT OOP library's `UnitConverter`
and `HysteresisSwitch`, and watch a test in simulated time blow a gust through the alarm. You learn
how a switching band keeps the alarm on after a gust, how the Beaufort force follows from the wind
speed, and why the test checks the numbers instead of comparing a function with itself.

## What you learn

- The alarm goes on above 8 m/s and off only below 3 m/s: a wind that drops back to 5 m/s after a
  gust keeps it on, and the equipment stays stopped until the wind has really eased.
- The Beaufort force is (v / 0.836)^(2/3), rounded: 2 m/s is force 2, 5 m/s force 3, 10 m/s
  force 5.
- A test needs values worked out apart from the code: the classic test used to compare
  `MS_TO_BFT` with itself, which passes whatever it gives.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/wind_speed_alarm/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/wind_speed_alarm/non-oop
    PASS [1/2] TEST_PROGRAM::WindSpeedAlarmClassicConvertsAndRaisesAlarm (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::WindSpeedAlarmClassicHoldsThroughTheGust (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5129ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`:

    ```st
    BeaufortIndex := MS_TO_BFT(MS := WindMetersPerSecond);
    WindAlarm(In := WindMetersPerSecond, HIGH_LIMIT := REAL#8.0, LOW_LIMIT := REAL#3.0);
    AlarmActive := WindAlarm.Q;
    ```

    `HYST` sets `Q` above `HIGH_LIMIT`, clears it below `LOW_LIMIT`, and keeps it in between.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/wind_speed_alarm/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/wind_speed_alarm/oop
    PASS [1/8] TEST_PROGRAM::WindSpeedAlarmOopAdaptConversionIntoAlarm (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::WindSpeedAlarmTracksWindSpeedTransitions (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::WindSpeedAlarmStaysLatchedOnRepeatedHighReads (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::WindSpeedAlarmExactLimitsLandInWindow (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::WindSpeedAlarmConverterMatchesClassicHelper (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::WindSpeedAlarmCalmWindReturnsZeroBeaufortAndNoAlarm (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::WindSpeedAlarmHurricaneForceLatchesAndPersistsAcrossWindow (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::WindSpeedAlarmHoldsThroughTheGust (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (8528ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It sets the converter and the switch up in its first
   scan, with limits of 3 and 8 m/s in a `RealRange`, and converts and switches in every scan.

5. Read `WindSpeedAlarmHoldsThroughTheGust` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time: 2 m/s for 1 s, a gust of 10 m/s for 1 s, 5 m/s for 2 s, then 2 m/s.

## What happened

**The band outlasts the gust.** The alarm is off in the calm, comes on with the gust in cycle 11,
stays on at 5 m/s through cycle 40, inside the band, and goes off in cycle 41, when the wind is down
to 2 m/s. The first Try-it raises the low limit to 6 m/s, and 5 m/s clears the alarm: the equipment
would restart between gusts. The second raises the high limit to 12 m/s, and the gust never trips
the alarm.

**The Beaufort force.** The test checks the force at each wind speed: 2 m/s gives 1.79, force 2,
a light breeze; 10 m/s gives 5.23, force 5; 5 m/s gives 3.29, force 3. The classic test now
checks 10 m/s against force 5, worked out from the formula.

**Blocks or components.** The classic program passes the limits to `HYST` in every call; the OOP
program sets them once in a `RealRange`, and `HysteresisSwitch` refuses a high limit below the
low one. Its tests show the limits themselves inside the band and a hurricane-force wind latching
the alarm.

```mermaid
sequenceDiagram
    participant Main
    participant U as Converter (UnitConverter)
    participant W as WindAlarm (HysteresisSwitch)
    Main->>U: BeaufortFromMetersPerSecond(wind)
    U-->>Main: the force
    Main->>W: Update(wind)
    W-->>Main: on above 8 m/s, off below 3 m/s, held between
```

## Try it yourself

- Raise the classic test's low limit to 6 m/s: in `non-oop/src/Tests.st`, change
  `WindAlarm(In := Wind, HIGH_LIMIT := REAL#8.0, LOW_LIMIT := REAL#3.0);` to
  `WindAlarm(In := Wind, HIGH_LIMIT := REAL#8.0, LOW_LIMIT := REAL#6.0);` and run the classic tests
  again:

    ```bash
    trust-dev test --project examples/OSCAT/wind_speed_alarm/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::WindSpeedAlarmClassicHoldsThroughTheGust src/Tests.st:46 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 40, t = T#3900ms)
    1 passed, 1 failed, 0 errors (5111ms)
    ```

    At 5 m/s the alarm clears, before the wind has eased. Change it back afterwards.
- Raise the OOP test's high limit to 12 m/s: in `oop/src/Tests.st`, change
  `GustLimits.High := REAL#8.0;` to `GustLimits.High := REAL#12.0;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/wind_speed_alarm/oop
    ```

    ```text
    FAIL [8/8] TEST_PROGRAM::WindSpeedAlarmHoldsThroughTheGust src/Tests.st:194 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 11, t = T#1s)
    7 passed, 1 failed, 0 errors (8284ms)
    ```

    The 10 m/s gust passes without an alarm. Change it back afterwards.
- Many cranes alarm on the mean wind over 10 s as well as on gusts: filter the wind speed with
  `FT_PT1` and a time constant of 10 s, give it a second band, and work out when it trips for the
  test's gust.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  program holds a converter and a switch.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: a real anemometer input (the programs watch a constant 10 m/s), a
  time the wind must stay high before the alarm, and the stop itself, which on a crane belongs to
  its safety-rated wind protection.
- When not to use this: equipment the manufacturer protects with its own wind sensor and stop.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
