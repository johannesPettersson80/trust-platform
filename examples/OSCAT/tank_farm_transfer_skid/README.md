# Tank Farm: Alarms That Are Acknowledged, Not Erased

A tank farm of two areas, two tanks each, raises a high-level alarm per tank, and the operator can
stop the transfers of one area. Run the classic version, one function block around OSCAT's `HYST`,
and the OOP version, a composite of farm, areas and tanks that an iterator walks, and watch tests in
simulated time raise, acknowledge and clear alarms. You learn the difference between an active and
an unacknowledged alarm, why an acknowledgement never erases an alarm, and how a command given to a
node of a tree reaches every tank below it.

## What you learn

- An alarm is active while its tank is high, and unacknowledged from the moment it comes until the
  operator acknowledges it: an acknowledgement silences the horn but leaves an active alarm on, and
  an alarm that clears before anyone acknowledges it stays unacknowledged. This example's
  acknowledgement erased the alarms.
- A high alarm comes above 90 % and goes below 85 %; this example's band reached down to 5 %, so an
  alarm stayed on until the tank was nearly empty.
- An area stop holds both tanks of that area until a reset. It is an operating stop: an emergency
  stop belongs to the plant's hardwired safety, not to a PLC command.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/tank_farm_transfer_skid/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/tank_farm_transfer_skid/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicTankFarmAcknowledgesAlarmsTheRightWay (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicTankFarmStopsOneAreaUntilReset (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6400ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `TankFarmClassic` marks a new alarm
   unacknowledged when it comes, and lets the acknowledgement clear only that mark:

    ```st
    IF High[Index].Q AND NOT AlarmActive[Index] THEN
        AlarmUnacked[Index] := TRUE;
    END_IF;
    AlarmActive[Index] := High[Index].Q;
    IF AcknowledgeEdge.Q THEN
        AlarmUnacked[Index] := FALSE;
    END_IF;
    ```

    `High` holds one `HYST` per tank, on above 90 % and off below 85 %. An area stop sets the stop of
    both its tanks, and only the reset clears them.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/tank_farm_transfer_skid/oop
    ```

    ```text
    Running 4 ST test(s) in examples/OSCAT/tank_farm_transfer_skid/oop
    PASS [1/4] TEST_PROGRAM::TankFarmAcknowledgesAlarmsTheRightWay (src/Tests.st) [0ms]
    PASS [2/4] TEST_PROGRAM::TankFarmStopsOneAreaUntilReset (src/Tests.st) [0ms]
    PASS [3/4] TEST_PROGRAM::TankFarmIteratorVisitsEveryTankOnce (src/Tests.st) [0ms]
    PASS [4/4] TEST_PROGRAM::TankFarmAcknowledgesOneTankAlone (src/Tests.st) [0ms]
    4 passed, 0 failed, 0 errors (8145ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `TankNode`, `AreaNode` and `FarmNode` all implement
   `IPlantNode`: each answers its counts and takes `StopTransfers`, `ResetStops` and `Acknowledge`,
   and an area or the farm passes each command on to its children. A tank's high alarm is the OSCAT
   OOP library's `HysteresisSwitch`. `Main` walks the tree, the iterator, to count the tanks in
   alarm:

    ```st
    FOR AreaNumber := INT#1 TO Farm.ChildCount DO
        Area := Farm.GetChild(Index := AreaNumber);
        FOR TankNumber := INT#1 TO Area.ChildCount DO
            Tank := Area.GetChild(Index := TankNumber);
            TanksInAlarm := TanksInAlarm + Tank.ActiveAlarmCount;
        END_FOR;
    END_FOR;
    ```

    The alarm lamp is on while an alarm is active, the horn while one is unacknowledged.

5. Read `TankFarmAcknowledgesAlarmsTheRightWay` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs for 60 cycles, 6 s of
   simulated time, raising tank 1 from cycle 10 to cycle 29 and tank 4 from cycle 40 to cycle 49.

## What happened

**Active and acknowledged.** Tank 1 rises above 90 % in cycle 10: a new alarm, active and
unacknowledged. The farm is acknowledged in cycle 20: the alarm is still active, as the tank is
still high, but acknowledged, so the horn stops and the lamp stays on. Tank 1 falls below 85 % in
cycle 30: back to normal. This example's acknowledgement erased the alarms, and its test said so:
two alarms before, none after. The first Try-it announces an active alarm afresh in every scan,
and one scan after the acknowledgement it is unacknowledged again.

**Cleared, not yet acknowledged.** Tank 4 rises in cycle 40 and falls back in cycle 50 before anyone
has acknowledged it: no longer active, but still unacknowledged, so the operator still learns of
it, until the acknowledgement in cycle 60.

**The band.** The second Try-it puts back this example's low limit of 5 %, and tank 1, back at 50 %
in cycle 30, is still in alarm.

**One area stopped.** Area 2 is stopped in cycle 5: its two tanks stop, area 1's go on, and they stay
stopped until the reset in cycle 15. This example's stop never let go, and its alarms were fixed in
the code rather than measured: the program never passed the tanks a level.

```mermaid
sequenceDiagram
    participant Main
    participant F as Farm (FarmNode)
    participant A as Area (AreaNode)
    participant T as Tank (TankNode)
    Main->>F: UpdateLevels(levels)
    Main->>F: StopArea(2), Acknowledge(), ResetStops()
    F->>A: StopTransfers(), Acknowledge(), ResetStops()
    A->>T: StopTransfers(), Acknowledge(), ResetStops()
    Main->>A: GetChild(index), walking the tree
    T-->>Main: ActiveAlarmCount
```

## Try it yourself

- Announce the classic alarm in every scan: in `non-oop/src/Main.st`, change
  `IF High[Index].Q AND NOT AlarmActive[Index] THEN` to `IF High[Index].Q THEN` and run the classic
  tests again:

    ```bash
    trust-dev test --project examples/OSCAT/tank_farm_transfer_skid/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicTankFarmAcknowledgesAlarmsTheRightWay src/Tests.st:31 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 29, t = T#2800ms)
    1 passed, 1 failed, 0 errors (6251ms)
    ```

    The horn comes back the scan after the acknowledgement. Change it back afterwards.
- Put back the old band in the OOP tank: in `oop/src/Main.st`, change `Limits.Low := REAL#85.0;` to
  `Limits.Low := REAL#5.0;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/tank_farm_transfer_skid/oop
    ```

    ```text
    FAIL [1/4] TEST_PROGRAM::TankFarmAcknowledgesAlarmsTheRightWay src/Tests.st:39 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0, actual 1 (cycle 30, t = T#2900ms)
    3 passed, 1 failed, 0 errors (8154ms)
    ```

    At 50 % the tank is still in alarm. Change it back afterwards.
- Add a third area with one tank, and work out what `Farm.ChildCount` and the walk must change to
  reach it.

## Reference

- Patterns used: [composite](../../../docs/guides/oop-concepts-in-st.md#composite), walked by an
  iterator, the `GetChild` loop in `Main`, with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: the transfers themselves, the pumps and valves that a stop halts;
  alarm priorities, shelving and a time stamp per alarm, which an alarm system keeps; and the
  plant's emergency stop, which belongs to its safety.
- When not to use this: a farm whose alarms the operator station manages, with the PLC only
  reporting levels.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interface, the tank, the area, the farm and `Main`, and `oop/src/Tests.st`, the OOP project.
  The OOP project's `io.toml` declares an MQTT broker at `127.0.0.1:1883`, and its safe state
  switches the area-stopped output off; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Farm.AreaStopCommand` | `%IX0.0` | IN |
| `Farm.AcknowledgeCommand` | `%IX0.1` | IN |
| `Farm.ResetCommand` | `%IX0.2` | IN |
| `Farm.AreaIndex` | `%IW2` | IN |
| `Farm.Level1Raw` | `%IW4` | IN |
| `Farm.Level2Raw` | `%IW6` | IN |
| `Farm.Level3Raw` | `%IW8` | IN |
| `Farm.Level4Raw` | `%IW10` | IN |
| `Farm.AreaStoppedOut` | `%QX0.0` | OUT |
| `Farm.AlarmLampOut` | `%QX0.1` | OUT |
| `Farm.AlarmHornOut` | `%QX0.2` | OUT |
