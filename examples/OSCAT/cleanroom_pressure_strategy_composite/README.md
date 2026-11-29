# Cleanroom Pressure Cascade: Strategy and Composite

A cleanroom suite holds two rooms at different pressures, room 1 five pascal above room 2, and
supplies them through one damper. Three modes set the target: normal, cleaning (5 Pa higher) and
emergency (vented to 0 Pa). Run the classic version and the OOP version of the cascade and read how
the OOP version puts each mode behind one interface and the rooms in a tree that the controller
asks as a whole. You learn the Strategy and Composite patterns in Structured Text, and how a
proportional damper command follows the pressure error.

## What you learn

- Strategy: each mode is a function block behind `IPressureStrategy` that gives the target from
  the base pressure; the controller picks one and asks it, so a new mode is a new function block.
- Composite: a suite and a room both implement `IRoomNode`, so the controller asks the suite for
  its pressure error and its alarms without knowing how many rooms it holds.
- The damper command is proportional to the suite's total pressure error, 2 % per pascal, held
  between 0 and 100 %; it moves with the error and has no integral to remove a lasting offset.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cleanroom_pressure_strategy_composite/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/cleanroom_pressure_strategy_composite/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicCleanroomBranchesOnMode (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicCleanroomDamperFollowsTheTotalError (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5705ms)
    ```

2. Read the classic cascade, `ClassicCleanroomCascade` in `non-oop/src/Main.st`. Its `Update`
   picks the target with an `IF` on the mode (3 emergency, 0 Pa; 2 cleaning, 20 Pa; otherwise
   normal, 15 Pa), counts the alarms of the two rooms, and computes the damper command:

    ```st
    ErrorSum := (Target - Room1Pressure) + ((Target - REAL#5.0) - Room2Pressure);
    Update := LIMIT(REAL#0.0, ErrorSum * REAL#2.0, REAL#100.0);
    ```

    A room alarms when its pressure is more than 10 Pa from its target, and room 1 also while its
    door is open.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cleanroom_pressure_strategy_composite/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/cleanroom_pressure_strategy_composite/oop
    PASS [1/8] TEST_PROGRAM::CleanroomStrategiesChangeTarget (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::CleanroomCompositeAggregatesRoomAlarms (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::CleanroomCascadeCyclesAllStrategiesOnOneInstance (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::CleanroomStrategiesInIsolationProduceCorrectTargets (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::CleanroomCompositeAggregatesAcrossBothChildren (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::CleanroomEmergencyDrivesZeroPressureOnSameCycle (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::CleanroomDamperCommandSaturatesAtHighEnd (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::CleanroomDoorOpenAlarmsRoom1Only (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (6390ms)
    ```

4. Read the keystone, `PressureCascadeController.Update` in `oop/src/Main.st`. It picks the
   strategy, asks it for the target, and passes the target to the suite:

    ```st
    ActiveModeIdValue := ActiveStrategy.ModeId;
    Target := ActiveStrategy.TargetPressure(BasePressurePa := REAL#15.0);
    Suite.UpdateSuite(Room1Pressure := Room1Pressure, Room2Pressure := Room2Pressure, TargetPressure := Target, DoorOpen := DoorOpen);
    SupplyDamperCommandValue := LIMIT(REAL#0.0, Suite.PressureError * REAL#2.0, REAL#100.0);
    ```

    `RoomSuite` holds two `RoomNode`s and gives room 2 the target less 5 Pa; its `PressureError`
    and `AlarmCount` are the sums of its rooms'.

5. Read `CleanroomDamperCommandSaturatesAtHighEnd` in `oop/src/Tests.st`. With both rooms at 0 Pa
   the command is 50 % in normal mode (15 + 10 Pa of error) and 70 % in cleaning mode; at -40 Pa it
   is held at 100 %, and at 40 Pa at 0 %.

## What happened

**A mode is an object.** The classic `IF` holds every mode's target in the cascade. In the OOP
version `NormalPressureStrategy`, `CleaningPressureStrategy` and `EmergencyPressureStrategy` each
answer `TargetPressure`, and the controller holds the chosen one as an `IPressureStrategy`. A
decontamination mode would be a fourth function block and one more branch where the mode is
picked.

**The rooms as a tree.** The controller asks `Suite` for one error and one alarm count. A second
suite, or a building of suites, would implement `IRoomNode` too and sum its children; the
controller would not change. In the classic version both rooms' formulas sit in the cascade.

**A proportional command.** The command moves with the error: with room 1 at 10 Pa and room 2 at
5 Pa, normal mode's error is 5 + 5 = 10 Pa and the damper 20 %, as the classic test checks. A
lasting disturbance leaves a lasting error, which an integral term would remove; the chiller
example, `../chiller_temperature_pid`, shows a PI controller. `AlarmOut` shows the alarms active
now and clears when the rooms return. `Main` sets the controller up once, in its first scan.

```mermaid
sequenceDiagram
    participant Main
    participant C as PressureCascadeController
    participant S as ActiveStrategy (IPressureStrategy)
    participant R as Suite (RoomSuite)
    Main->>C: Update(ModeRequest, Room1Pressure, Room2Pressure, DoorOpen)
    C->>C: pick Normal, Cleaning or Emergency
    C->>S: TargetPressure(BasePressurePa := 15)
    S-->>C: target
    C->>R: UpdateSuite(pressures, target, DoorOpen)
    R-->>C: PressureError, AlarmCount
    C-->>Main: damper command, 0 to 100 %
```

## Try it yourself

- Make the classic damper respond more strongly: in `non-oop/src/Main.st`, change
  `ErrorSum * REAL#2.0` to `ErrorSum * REAL#3.0` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cleanroom_pressure_strategy_composite/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ClassicCleanroomDamperFollowsTheTotalError src/Tests.st:22 [0ms]
        reason   : ASSERT_NEAR failed: expected 20, actual 30, delta 0.0010000000474974513, diff 10
    1 passed, 1 failed, 0 errors (5837ms)
    ```

    The same 10 Pa of error now gives 30 %. Change it back afterwards.
- Let the emergency mode keep the normal target: in `oop/src/Main.st`, change
  `TargetPressure := REAL#0.0;` to `TargetPressure := BasePressurePa;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cleanroom_pressure_strategy_composite/oop
    ```

    ```text
    FAIL [4/8] TEST_PROGRAM::CleanroomStrategiesInIsolationProduceCorrectTargets src/Tests.st:68 [0ms]
        reason   : ASSERT_NEAR failed: expected 0, actual 15, delta 0.0010000000474974513, diff 15
    7 passed, 1 failed, 0 errors (6684ms)
    ```

    Only the strategy changed, and only the strategy's test fails. Change it back afterwards.
- Add a decontamination mode: a function block that implements `IPressureStrategy` with its own
  target, a mode number for it, and a test of its target.

## Reference

- Patterns used: [Strategy](../../../docs/guides/oop-concepts-in-st.md#strategy) and
  [Composite](../../../docs/guides/oop-concepts-in-st.md#composite), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [IMPLEMENTS](../../../docs/guides/oop-concepts-in-st.md#implements),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- What the example leaves out: offsets per room and mode (room 2 is always 5 Pa below room 1), a
  delay before an open door alarms, recipe-driven mode changes, a tree deeper than suite and room,
  an alarm when the damper is held at a limit, and an integral term in the damper command.
- When not to use this: one room with one mode, where an `IF` and one formula are shorter, or a
  single level of rooms that will not grow.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interfaces, the three strategies, the room and the suite, the controller and `Main`, and
  `oop/src/Tests.st`, the OOP project. The OOP project's `io.toml` declares a Modbus TCP device
  (unit 160 at `127.0.0.1:1511`) and an MQTT broker at `127.0.0.1:1883`, and its safe state opens
  the supply damper fully, so that the suite stays above its neighbours while the supply fan runs;
  its `runtime.toml` exposes
  `Cascade.ActiveModeId`, `Cascade.SupplyDamperCommand` and `Cascade.AlarmCount` over OPC UA.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Cascade.ModeRequest` | `%IW2` | IN |
| `Cascade.Room1PressureRaw` | `%IW4` | IN |
| `Cascade.Room2PressureRaw` | `%IW6` | IN |
| `Cascade.DoorOpen` | `%IX0.0` | IN |
| `Cascade.SupplyDamperRaw` | `%QW2` | OUT |
| `Cascade.AlarmOut` | `%QX0.0` | OUT |
