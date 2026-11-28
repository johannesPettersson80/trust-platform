# Temperature Zone Composition: Two Zones, One Pattern

A test rig has two climate cabinets, each with a sensor, a heater and a frost and overheat alarm.
Every zone needs the same three blocks: a filter for its sensor, a PID controller for its heater
and a window alarm. Run the classic version, a zone block built on OSCAT's `FT_PT1` and `CTRL_PID`
used once per zone, and the OOP version, a zone component built on the OSCAT OOP library's
`Pt1Filter` and `PidController`, and watch tests in simulated time bring both cabinets to their
targets. You learn how one composed zone serves any number of zones, how to work out where a
heater settles, and what a window alarm catches that a high alarm misses.

## What you learn

- Composition: a zone owns its filter, controller, alarm and, here, the simulated cabinet; a
  second zone is a second instance with a target of its own, not a second copy of the code.
- Where each zone settles follows from the cabinet: 15 °C ambient plus 0.15 K per % of heating,
  so 23 °C needs 53.3 % and 22 °C needs 46.7 %, and the controller's integral finds them.
- A window alarm, outside 5 to 30 °C, catches frost as well as overheating; a cabinet that starts
  at 3 °C alarms until it is warm.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/temperature_zone_composition/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/temperature_zone_composition/non-oop
    PASS [1/2] TEST_PROGRAM::TemperatureZoneClassicRepeatsTheThreeBlockPattern (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::TemperatureZoneClassicZonesSettleAtTheirTargets (src/Tests.st) [6ms]
    2 passed, 0 failed, 0 errors (5697ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ZoneModel` is the simulated cabinet:

    ```st
    Settled := REAL#15.0 + REAL#0.15 * LIMIT(REAL#0.0, HeaterPercent, REAL#100.0);
    TemperatureC := TemperatureC + (Settled - TemperatureC) * REAL#0.1 / REAL#20.0;
    ```

    Called once per 100 ms scan, it moves the temperature a two-hundredth of the way to its settled
    value: a first-order lag of 20 s. `ClassicZoneControl` advances the cabinet with the last
    command, smooths its temperature with `FT_PT1` (1 s), runs `CTRL_PID` in automatic (`KP := 20`
    % per K, `TN := 20` s) towards `TargetC`, and alarms outside 5 to 30 °C. `Main` uses it twice.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/temperature_zone_composition/oop
    ```

    ```text
    Running 4 ST test(s) in examples/OSCAT/temperature_zone_composition/oop
    PASS [1/4] TEST_PROGRAM::TemperatureZoneComponentComposesFilterControllerAndAlarm (src/Tests.st) [0ms]
    PASS [2/4] TEST_PROGRAM::TemperatureZoneZonesSettleAtTheirTargets (src/Tests.st) [7ms]
    PASS [3/4] TEST_PROGRAM::TemperatureZoneAlarmsForFrostAtAColdStart (src/Tests.st) [0ms]
    PASS [4/4] TEST_PROGRAM::TemperatureZoneTwoInstancesAreIndependent (src/Tests.st) [0ms]
    4 passed, 0 failed, 0 errors (9090ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `TemperatureZoneController` configures its filter and
   controller in `Initialize(StartC := ...)`, and `Update` runs the zone:

    ```st
    Cabinet(HeaterPercent := CommandValue, StartC := StartValue);
    FilteredTemperatureValue := Filter.Update(Sample := Cabinet.TemperatureC);
    CommandValue := Controller.Update(Actual := FilteredTemperatureValue, Target := TargetTemperature);
    AlarmValue := (FilteredTemperatureValue < REAL#5.0) OR (FilteredTemperatureValue > REAL#30.0);
    ```

    `Main` sets both zones up in its first scan, at 21 and 18 °C, and runs them in every scan with
    targets of 23 and 22 °C.

5. Read `TemperatureZoneZonesSettleAtTheirTargets` in `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs both zones for 1,200
   cycles, 120 s of simulated time, and remembers whether either ever alarmed.

## What happened

**Both zones settle.** After 120 s, zone A is at 23 °C within 0.1 K with 53.3 % of heat, and zone B
at 22 °C with 46.7 %. With this gain and integral time the zones come up without overshoot, worked
out from the cabinet's and the controller's equations before the test was written. The first
Try-it lowers the gain to 5 % per K, and zone A is still at 22.78 °C after 120 s.

**The first scans.** The cabinet's first step, with no heat yet, takes zone A from 21 to 20.97 °C.
OSCAT's controller only sets its integrator up on its first call and gives 0 %. In the second scan
it gives its gain times the error plus its gain over its integral time times the integral:
20 × (2.033 + 2.031 × 0.1 / 20) = 40.86 %, as
`TemperatureZoneComponentComposesFilterControllerAndAlarm` checks.

**Frost and heat.** A cabinet that starts at 3 °C alarms for frost; it heats at full power and the
alarm is gone within 5 s. The second Try-it keeps only the overheat side, and the cold cabinet
raises nothing. The classic project used to raise a high alarm (`HYST`, on above 30 °C) where the
OOP one checked the window; both now check the window.

**Blocks or components.** The classic `ClassicZoneControl` already composes the blocks, a classic
function block used twice. The OOP component takes its start through `Initialize`, configures its
library components once, and shows its state as properties.

```mermaid
sequenceDiagram
    participant Main
    participant Z as ZoneA (TemperatureZoneController)
    participant C as Cabinet (ZoneModel)
    participant P as Controller (PidController)
    Main->>Z: Update(TargetTemperature := 23 C)
    Z->>C: the last heating command
    C-->>Z: the temperature, through the 1 s filter
    Z->>P: Update(filtered temperature, 23 C)
    P-->>Z: the heating; alarm outside 5 to 30 C
```

## Try it yourself

- Lower the classic controller's gain: in `non-oop/src/Main.st`, change `KP := REAL#20.0` to
  `KP := REAL#5.0` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/temperature_zone_composition/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::TemperatureZoneClassicZonesSettleAtTheirTargets src/Tests.st:39 [6ms]
        reason   : ASSERT_NEAR failed: expected 23, actual 22.780223846435547, delta 0.10000000149011612, diff 0.21977615356445313 (cycle 1200, t = T#119900ms)
    1 passed, 1 failed, 0 errors (5600ms)
    ```

    With a quarter of the gain the zone gets there, but more slowly. Change it back afterwards.
- Watch only for overheating: in `oop/src/Main.st`, change
  `AlarmValue := (FilteredTemperatureValue < REAL#5.0) OR (FilteredTemperatureValue > REAL#30.0);`
  to `AlarmValue := FilteredTemperatureValue > REAL#30.0;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/temperature_zone_composition/oop
    ```

    ```text
    FAIL [3/4] TEST_PROGRAM::TemperatureZoneAlarmsForFrostAtAColdStart src/Tests.st:82 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 1, t = T#0s)
    FAIL [4/4] TEST_PROGRAM::TemperatureZoneTwoInstancesAreIndependent src/Tests.st:114 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 1, t = T#0s)
    2 passed, 2 failed, 0 errors (9288ms)
    ```

    A cabinet at 3 °C raises no alarm. Change it back afterwards.
- Add a third zone with a target of 25 °C, starting at 20 °C, and work out its heating once it has
  settled before you write the test.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: real sensors and heaters (the cabinets are models in the program),
  a delay before an alarm, cooling, and a bumpless switch to manual for a technician.
- When not to use this: a single zone that will stay single, where the classic block is shorter.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the cabinet, the zone and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds
  inputs or outputs. The cabinets are a simulation.
