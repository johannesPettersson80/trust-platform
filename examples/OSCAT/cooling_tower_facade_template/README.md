# Cooling Tower Cell: Facade and Template Method

A utility cooling tower rejects condenser heat with a two-stage fan, keeps its basin from freezing
with a heater, and bleeds water off when the conductivity climbs. Summer and winter run the same
sequence with different thresholds. Run the classic version, one function block whose `IF` picks
the season's thresholds, and the OOP version, in which one cell runs a summer or a winter template,
and watch a test in simulated time count the fan's run time with OSCAT's `ONTIME`. You learn how
a template keeps one sequence for several seasons, what a facade hides from the rest of the plant,
and how a run-time meter counts.

## What you learn

- Template Method: the base function block writes the sequence once and asks its own methods for
  the thresholds; each season overrides only those methods, so a third season is a new function
  block, not a third copy of the sequence.
- Facade: the rest of the plant calls one cell and reads its properties; which template ran, and
  the meter that counts the fan's run time, stay inside it.
- A run-time meter adds the time since its last call in every scan its input is on, and keeps the
  part of a second it has not counted yet, so the part second before a stop is not lost.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cooling_tower_facade_template/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/cooling_tower_facade_template/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicCoolingTowerBranchesOnSeason (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicCoolingTowerCountsTheFanRunTime (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5261ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block sets the fan threshold to
   26 °C and the freeze threshold to -10 °C in summer, and to 32 °C and 4 °C in winter
   (`SeasonRequest` 2), then runs the sequence:

    ```st
    IF WaterTempC > (FanThreshold + REAL#5.0) THEN
        FanStage := INT#2;
    ELSIF WaterTempC > FanThreshold THEN
        FanStage := INT#1;
    ELSE
        FanStage := INT#0;
    END_IF;
    BasinHeater := OutdoorTempC < FreezeThreshold;
    BleedValve := ConductivityUs > REAL#1800.0;
    FanRunMeter(IN := FanStage > INT#0, RST := FALSE, SECONDS := FanRunSeconds, CYCLES := FanStarts);
    ```

    The fan runs at stage 1 above the threshold and at stage 2 above the threshold plus 5 °C; the
    bleed opens above 1,800 µS/cm in both seasons. `ONTIME` counts the seconds its input is on in
    `SECONDS` and the times it switches on in `CYCLES`.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cooling_tower_facade_template/oop
    ```

    ```text
    Running 11 ST test(s) in examples/OSCAT/cooling_tower_facade_template/oop
    PASS [1/11] TEST_PROGRAM::CoolingTowerFacadeUsesSummerTemplate (src/Tests.st) [0ms]
    PASS [2/11] TEST_PROGRAM::CoolingTowerWinterTemplateEnablesFreezeProtection (src/Tests.st) [0ms]
    PASS [3/11] TEST_PROGRAM::CoolingTowerSwitchesBetweenSummerAndWinterTemplates (src/Tests.st) [0ms]
    PASS [4/11] TEST_PROGRAM::CoolingTowerSummerFanStageBoundaries (src/Tests.st) [0ms]
    PASS [5/11] TEST_PROGRAM::CoolingTowerWinterFanStageBoundaries (src/Tests.st) [0ms]
    PASS [6/11] TEST_PROGRAM::CoolingTowerFreezeThresholdBoundaries (src/Tests.st) [0ms]
    PASS [7/11] TEST_PROGRAM::CoolingTowerConductivityBleedBoundary (src/Tests.st) [0ms]
    PASS [8/11] TEST_PROGRAM::CoolingTowerSummerTemplateIsolatedHookOverrides (src/Tests.st) [0ms]
    PASS [9/11] TEST_PROGRAM::CoolingTowerWinterTemplateIsolatedHookOverrides (src/Tests.st) [0ms]
    PASS [10/11] TEST_PROGRAM::CoolingTowerFacadePropertiesReflectLastUpdate (src/Tests.st) [0ms]
    PASS [11/11] TEST_PROGRAM::CoolingTowerCountsTheFanRunTime (src/Tests.st) [0ms]
    11 passed, 0 failed, 0 errors (7511ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `BaseTowerSeasonTemplate.RunTemplate` holds the same
   sequence and asks `FanThreshold()`, `FreezeThreshold()`, `ConductivityLimit()` and `SeasonId()`
   for its numbers; `SummerTowerTemplate` and `WinterTowerTemplate` extend it and override all of
   them but the conductivity limit. The cell, `CoolingTowerCell`, picks the template and meters the
   fan:

    ```st
    IF SeasonRequest = INT#2 THEN
        LastResult := Winter.RunTemplate(WaterTempC := WaterTempC, OutdoorTempC := OutdoorTempC, ConductivityUs := ConductivityUs);
    ELSE
        LastResult := Summer.RunTemplate(WaterTempC := WaterTempC, OutdoorTempC := OutdoorTempC, ConductivityUs := ConductivityUs);
    END_IF;
    RuntimeMeter.Update(Input := LastResult.FanStage > INT#0);
    ```

    `Main` passes the inputs, whole degrees and µS/cm, to `Tower.Update` and copies `FanStage`,
    `BasinHeater` and `BleedValve` to its outputs. `RuntimeMeter` is the OSCAT OOP library's
    `OntimeMeter`, which calls `ONTIME`; the cell shows its count as `FanRunSeconds` and
    `FanStarts`.

5. Read `CoolingTowerCountsTheFanRunTime` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time: summer water at 32 °C for 30 cycles, 20 °C for the next 10, and 28 °C from
   cycle 41.

## What happened

**One sequence, two seasons.** `RunTemplate` stages the fan, arms the heater and opens the bleed in
one place, and each call of `FanThreshold()` or `FreezeThreshold()` runs the season's override.
Summer water at 32 °C is above 26 + 5 °C, so the fan runs at stage 2; in winter, water at 31.9 °C
is below the 32 °C threshold and the fan is off, as `CoolingTowerWinterFanStageBoundaries` checks.
Every threshold is strict: at exactly 26 °C the summer fan stays off and at exactly 4 °C the winter
heater stays off, as the boundary tests check; the first Try-it runs into the summer one.

**One object for the plant.** `Main` calls `Tower.Update` and reads the cell's properties, whatever
the season; changing the season changes which template runs, not what `Main` calls.
`CoolingTowerSwitchesBetweenSummerAndWinterTemplates` checks that the winter heater does not stay on
when summer returns.

**Counting the run time.** In each cycle the fan runs, the meter adds the time since its call
before, and nothing in its first call. By cycle 30 it has 2.9 s: 2 whole seconds and 900 ms kept.
While the fan is stopped it adds nothing, and in cycle 41 the fan runs again at stage 1 and its
100 ms complete the third second. The fan has started twice. The second Try-it shows that the
meter's input decides what counts.

**Blocks or classes.** The classic block holds both seasons in one `IF`: a shoulder season is a
third branch with its own copy of the thresholds. In the OOP project it is a new function block
that extends the base and overrides three methods, and one more branch in the cell that runs it;
`RunTemplate` does not change.

```mermaid
sequenceDiagram
    participant Main
    participant Tower as Tower (CoolingTowerCell)
    participant Season as Summer or Winter template
    participant Meter as RuntimeMeter (OntimeMeter)
    Main->>Tower: Update(SeasonRequest, WaterTempC, OutdoorTempC, ConductivityUs)
    Tower->>Season: RunTemplate(...)
    Season-->>Tower: fan stage, basin heater, bleed valve, season
    Tower->>Meter: Update(Input := FanStage > 0)
    Main->>Tower: read FanStage, BasinHeater, BleedValve
```

## Try it yourself

- Run the classic test's second run at exactly the summer threshold: in `non-oop/src/Tests.st`,
  change `WaterTempC := REAL#28.0;` to `WaterTempC := REAL#26.0;` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cooling_tower_facade_template/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ClassicCoolingTowerCountsTheFanRunTime src/Tests.st:50 [0ms]
        reason   : ASSERT_EQUAL failed: expected 1, actual 0 (cycle 41, t = T#4s)
    1 passed, 1 failed, 0 errors (5314ms)
    ```

    Water at 26 °C is not above 26 °C, so the fan stays off. Change it back afterwards.
- Meter only the second stage: in `oop/src/Main.st`, change
  `RuntimeMeter.Update(Input := LastResult.FanStage > INT#0);` to
  `RuntimeMeter.Update(Input := LastResult.FanStage > INT#1);` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cooling_tower_facade_template/oop
    ```

    ```text
    FAIL [11/11] TEST_PROGRAM::CoolingTowerCountsTheFanRunTime src/Tests.st:266 [0ms]
        reason   : ASSERT_EQUAL failed: expected 3, actual 2 (cycle 41, t = T#4s)
    10 passed, 1 failed, 0 errors (7513ms)
    ```

    The second run, at stage 1, no longer counts. Change it back afterwards.
- Add a shoulder season: a `ShoulderTowerTemplate` that extends `BaseTowerSeasonTemplate` with
  season 3, a fan threshold of 29 °C and a freeze threshold of 0 °C, run by the cell when
  `SeasonRequest` is 3. Work out the fan stage at 33 °C and at 35 °C before you write the test.

## Reference

- Patterns used: [facade](../../../docs/guides/oop-concepts-in-st.md#facade) and
  [template method](../../../docs/guides/oop-concepts-in-st.md#template-method), with
  [inheritance](../../../docs/guides/oop-concepts-in-st.md#inheritance),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) (the base's `RunTemplate`
  runs the season's overrides) and [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out:
    - a switching band or a minimum run time per stage: water that hovers at a threshold switches
      the fan's stage in every scan in which it crosses;
    - ramping between the stages, and a bleed controlled to a conductivity setpoint;
    - several cells with lead and lag by run time, which `FanRunSeconds` would feed;
    - alarms, and a safe state for the outputs, which `io.toml` does not declare.
- When not to use this: a tower that runs one season, where the classic block is shorter, or
  seasons that differ in one setpoint, which is then a parameter rather than a template.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the record, the templates, the cell and `Main`, and `oop/src/Tests.st`, the OOP project. The OOP
  project's `io.toml` declares a Modbus TCP device (unit 170 at `127.0.0.1:1512`) and an MQTT
  broker at `127.0.0.1:1883`, and its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Tower.SeasonRequest` | `%IW0` | IN |
| `Tower.WaterTempRaw` | `%IW2` | IN |
| `Tower.OutdoorTempRaw` | `%IW4` | IN |
| `Tower.ConductivityRaw` | `%IW6` | IN |
| `Tower.FanStageRaw` | `%QW2` | OUT |
| `Tower.BasinHeaterOut` | `%QX0.0` | OUT |
| `Tower.BleedValveOut` | `%QX0.1` | OUT |
