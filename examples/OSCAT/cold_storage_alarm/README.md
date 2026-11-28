# Cold Storage Alarm: A Temperature in Kelvin and a Warm-Chamber Alarm

A cold-storage chamber reports its temperature in kelvin and raises an alarm when it warms above
−18 °C; the alarm clears only once the chamber is below −30 °C again, so that it does not chatter
while the chamber recovers from a defrost. Run the classic version, which calls OSCAT's
`TEMPERATURE` and `HYST`, and the OOP version, which uses the OSCAT OOP library's `UnitConverter`
and `HysteresisSwitch`. This is the worked example of the [OSCAT](../../../docs/public/develop/libraries/oscat.md)
and [OSCAT OOP](../../../docs/public/develop/libraries/oscat-oop.md) manuals. You learn what a
hysteresis band does and how to choose its two limits.

## What you learn

- A hysteresis switch goes on above its high limit and off below its low limit, and keeps its
  state in between, so a temperature that wobbles around one limit does not toggle the alarm.
- The low limit decides when the alarm clears: below −30 °C here, which suits a chamber that runs
  colder than that; a freezer held at −22 °C would keep the alarm on, and needs a band that ends
  above its normal temperature.
- The two versions use the same two library functions, as blocks with all their inputs or as
  components with methods.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's test:

    ```bash
    trust-dev test --project examples/OSCAT/cold_storage_alarm/non-oop
    ```

    ```text
    Running 1 ST test(s) in examples/OSCAT/cold_storage_alarm/non-oop
    PASS [1/1] TEST_PROGRAM::ColdStorageAlarmClassicDetectsWarmChamber (src/Tests.st) [0ms]
    1 passed, 0 failed, 0 errors (4690ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. It converts the chamber's −16 °C and calls the
   alarm with its limits:

    ```st
    TemperatureConversion(C := ChamberCelsius);
    WarmAlarm(
        In := ChamberCelsius,
        HIGH_LIMIT := REAL#0.0 - REAL#18.0,
        LOW_LIMIT := REAL#0.0 - REAL#30.0
    );
    ChamberKelvin := TemperatureConversion.YK;
    AlarmActive := WarmAlarm.Q;
    ```

    `TEMPERATURE` gives 257.15 K for −16 °C, and `HYST` turns `Q` on, as −16 °C is above −18 °C.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cold_storage_alarm/oop
    ```

    ```text
    Running 6 ST test(s) in examples/OSCAT/cold_storage_alarm/oop
    PASS [1/6] TEST_PROGRAM::ColdStorageAlarmOopDetectWarmChamber (src/Tests.st) [0ms]
    PASS [2/6] TEST_PROGRAM::ColdStorageAlarmTracksChamberTemperatureChanges (src/Tests.st) [0ms]
    PASS [3/6] TEST_PROGRAM::ColdStorageAlarmHoldsThroughHysteresisBand (src/Tests.st) [0ms]
    PASS [4/6] TEST_PROGRAM::ColdStorageAlarmBoundaryAtExactLimits (src/Tests.st) [0ms]
    PASS [5/6] TEST_PROGRAM::ColdStorageTwoChambersAreIsolated (src/Tests.st) [0ms]
    PASS [6/6] TEST_PROGRAM::ColdStorageInvertedLimitsRaiseError (src/Tests.st) [0ms]
    6 passed, 0 failed, 0 errors (7857ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It makes the whole call sequence in every scan, in the
   order its tests use: initialize, convert, set the limits, update.

    ```st
    AlarmLimits.Low := REAL#0.0 - REAL#30.0;
    AlarmLimits.High := REAL#0.0 - REAL#18.0;
    WarmAlarm.Initialize();
    WarmAlarm.SetLimits(Limits := AlarmLimits);
    AlarmActive := WarmAlarm.Update(MeasuredValue := ChamberCelsius);
    ```

    `SetLimits` checks the `RealRange` and keeps the old limits with `Error` set when the high limit
    is below the low one; `Initialize` and `SetLimits` keep the switch's state, so calling them in
    every scan does not reset the alarm.

5. Read `ColdStorageAlarmHoldsThroughHysteresisBand` in `oop/src/Tests.st`. At −10 °C the alarm
   goes on; at −22 °C and −28 °C, inside the band, it stays on; at −31 °C it goes off, and at
   −25 °C, inside the band again, it stays off.

## What happened

**The band.** Between −30 °C and −18 °C the switch keeps what it was. A chamber that warms above
−18 °C, during a defrost or with a door open, raises the alarm, and the alarm stays on while the
chamber cools until it is below −30 °C. `ColdStorageAlarmBoundaryAtExactLimits` shows that the
limits themselves are inside the band: −18 °C does not raise the alarm, −17.99 °C does, and only a
value below −30 °C clears it.

**Choosing the low limit.** The low limit should lie below the temperature at which the chamber
counts as cold again and above its normal temperature: here the chamber runs colder than −30 °C. A
freezer held at −22 °C would never get below −30 °C, so its alarm would stay on after the first
warm spell; −20 °C would suit it, a band of 2 K that still stops the chatter.

**Two forms of the same functions.** The classic program calls `TEMPERATURE` and `HYST` with all
their inputs in every call. The OOP program's `UnitConverter` and `HysteresisSwitch` take their
configuration through methods and check it, and a second chamber is a second instance of each, as
`ColdStorageTwoChambersAreIsolated` shows: each switch keeps its own state.

```mermaid
sequenceDiagram
    participant Main
    participant U as Converter (UnitConverter)
    participant W as WarmAlarm (HysteresisSwitch)
    Main->>U: KelvinFromCelsius(-16.0)
    U-->>Main: 257.15
    Main->>W: SetLimits(-30.0 .. -18.0)
    Main->>W: Update(-16.0)
    W-->>Main: TRUE, above the high limit
```

## Try it yourself

- Raise the alarm's limit to −15 °C in the classic test: in `non-oop/src/Tests.st`, change
  `HIGH_LIMIT := REAL#0.0 - REAL#18.0` to `HIGH_LIMIT := REAL#0.0 - REAL#15.0` and run the classic
  test again:

    ```bash
    trust-dev test --project examples/OSCAT/cold_storage_alarm/non-oop
    ```

    ```text
    FAIL [1/1] TEST_PROGRAM::ColdStorageAlarmClassicDetectsWarmChamber src/Tests.st:15 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE
    0 passed, 1 failed, 0 errors (4693ms)
    ```

    −16 °C lies inside the band now, below the high limit, and a switch that was never on stays
    off. Change it back afterwards.
- Let the chamber get colder than the band in the OOP test: in `oop/src/Tests.st`, change
  `REAL#0.0 - REAL#28.0` to `REAL#0.0 - REAL#31.0` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cold_storage_alarm/oop
    ```

    ```text
    FAIL [3/6] TEST_PROGRAM::ColdStorageAlarmHoldsThroughHysteresisBand src/Tests.st:67 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE
    5 passed, 1 failed, 0 errors (7703ms)
    ```

    −31 °C is below the low limit, so the alarm clears where the test expects it to hold. Change it
    back afterwards.
- Give a freezer held at −22 °C its own switch with the limits −20 °C and −18 °C, and a test that
  its alarm clears when it is back at −22 °C.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- The manuals that use this example: [OSCAT](../../../docs/public/develop/libraries/oscat.md) and
  [OSCAT OOP](../../../docs/public/develop/libraries/oscat-oop.md).
- What the example leaves out: a chamber whose temperature changes (the program reads a constant
  −16 °C), a defrost signal that suppresses the alarm while the chamber defrosts, a delay before
  the alarm, and an acknowledgement.
- When not to use this: one chamber with constant limits, where the classic program is shorter;
  the components earn their cost when a second chamber needs the same conversion and band.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
