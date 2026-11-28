# Cold Storage Plant: Composite, Observer and Mediator

A cold store runs two freezer rooms at −25 °C and two chiller rooms at 2 °C from one compressor
rack, and reports open doors and warm rooms to an energy tracker, a maintenance list and MQTT. Run
the classic version and the OOP version of the plant and read how the OOP version arranges the
rooms in a tree, lets a mediator decide the compressors and lets a bus tell the subscribers. You
learn the Composite, Observer and Mediator patterns in Structured Text, and why an alarm is
published once, not in every scan.

## What you learn

- Composite: a room and a cluster of rooms both implement `IColdNode`, so the plant asks each
  cluster for its demand and its alarms without knowing how many rooms it holds.
- Mediator: `CompressorRackMediator` alone decides how many compressors run, from the freezer and
  the chiller demand; the rooms do not know the rack.
- Observer: `ColdAlarmBus` calls its three subscribers when a cluster's alarm begins, once however
  long it lasts, so their counts and their maintenance list are alarms, not scans.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 20 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cold_storage_plant/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/cold_storage_plant/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicColdStoreCalculatesDemandInline (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicColdStoreCountsTheRoomsInAlarm (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5809ms)
    ```

2. Read the classic plant, `ClassicColdStorePlant` in `non-oop/src/Main.st`. One `Update` method
   adds 2 to the freezer demand for each freezer above −24 °C with its door shut and 1 to the
   chiller demand for each chiller above 3 °C with its door shut, counts the rooms in alarm, and
   runs one compressor for any freezer demand and a second for more freezer demand or any chiller
   demand. A room alarms with its door open or 5 K above its setpoint:

    ```st
    IF Freezer1Door OR (Freezer1Temp > REAL#-20.0) THEN
        AlarmCountValue := AlarmCountValue + INT#1;
    END_IF;
    ```

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/cold_storage_plant/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/cold_storage_plant/oop
    PASS [1/7] TEST_PROGRAM::ColdStoreMediatorPrioritizesFreezerDemand (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::ColdStoreObserverPublishesDoorAlarmToSubscribers (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::ColdStorePlantTracksDemandsAndAlarmsAcrossScans (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::ColdStoreMediatorPrioritizesFreezersWhenBothDemand (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::ColdStoreNoDemandWhenAllRoomsAtSetpoint (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::ColdStoreMaintenanceStackGrowsWithDoorEvents (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::ColdStoreMultipleSimultaneousDoorAlarms (src/Tests.st) [0ms]
    7 passed, 0 failed, 0 errors (8452ms)
    ```

4. Read the keystone, `ColdStorePlant.Update` in `oop/src/Main.st`. It updates the two clusters,
   publishes a cluster's alarm when it begins, and asks the mediator:

    ```st
    IF (Freezers.AlarmCount > INT#0) AND NOT FreezersAlarmedValue THEN
        AlarmBus.Publish(AlarmClass := BYTE#3, RoomId := INT#100, AlarmCode := WORD#16#A501);
    END_IF;
    FreezersAlarmedValue := Freezers.AlarmCount > INT#0;
    ```

    ```st
    RunningCompressorCountValue := Rack.Allocate(FreezerDemand := Freezers.DemandWeight, ChillerDemand := Chillers.DemandWeight, Compressor1Healthy := TRUE, Compressor2Healthy := TRUE, Compressor3Healthy := TRUE);
    ```

    Each `RoomNode` filters its temperature (1 s) and demands cooling more than 1 K above its
    setpoint with its door shut; a `RoomCluster` weights its rooms' demand, 2 for the freezers and
    1 for the chillers.

5. Read `ColdStoreMaintenanceStackGrowsWithDoorEvents` in `oop/src/Tests.st`. Freezer 1's door
   opens, stays open, shuts and opens again: one maintenance work item, still one, still one, two;
   a chiller door then adds the third.

## What happened

**Rooms in a tree.** The plant holds two `RoomCluster`s, and each holds two `RoomNode`s; all
implement `IColdNode`. The plant reads `DemandWeight` and `AlarmCount` from each cluster, and the
cluster sums its rooms. A third freezer would be a change inside the cluster, not in the plant.

**The rack decides.** `CompressorRackMediator.Allocate` runs compressor 1 for any freezer demand,
compressor 2 for more than one freezer's demand or any chiller demand, and compressor 3 when the
total demand exceeds 5, that is with all four rooms demanding. `Main` switches the compressor
outputs from that count. The classic version has two compressor stages and no third.

**An alarm told once.** A cluster's alarm goes to the energy tracker, which counts alarms, to the
maintenance subscriber, which pushes the cluster's room id onto a list of 32 work items, and to MQTT,
which marks a message ready. Published in every scan, it would add a work item per scan and fill
the list in about three seconds, as the first Try-it shows. `AlarmOut` and the plant's `AlarmCount`
are the rooms in alarm now, and clear when the doors shut. `Main` sets the plant up once, in its
first scan: its `Initialize` empties the maintenance list.

```mermaid
sequenceDiagram
    participant Main
    participant P as ColdStorePlant
    participant F as Freezers (RoomCluster)
    participant C as Chillers (RoomCluster)
    participant B as AlarmBus
    participant R as Rack (CompressorRackMediator)
    Main->>P: Update(temperatures, doors)
    P->>F: UpdateCluster(...)
    P->>C: UpdateCluster(...)
    P->>B: Publish(...), when a cluster's alarm begins
    P->>R: Allocate(FreezerDemand, ChillerDemand)
    R-->>P: compressors to run
    P-->>Main: RunningCompressorCount
```

## Try it yourself

- Publish the freezers' alarm in every scan: in `oop/src/Main.st`, change
  `IF (Freezers.AlarmCount > INT#0) AND NOT FreezersAlarmedValue THEN` to
  `IF Freezers.AlarmCount > INT#0 THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cold_storage_plant/oop
    ```

    ```text
    FAIL [6/7] TEST_PROGRAM::ColdStoreMaintenanceStackGrowsWithDoorEvents src/Tests.st:79 [0ms]
        reason   : ASSERT_EQUAL failed: expected 1, actual 2
    6 passed, 1 failed, 0 errors (8249ms)
    ```

    The door that stays open for a second scan adds a second work item. Change it back
    afterwards.
- Raise the classic chiller alarm's limit to 9 °C: in `non-oop/src/Main.st`, change
  `(Chiller1Temp > REAL#7.0)` to `(Chiller1Temp > REAL#9.0)` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/cold_storage_plant/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ClassicColdStoreCountsTheRoomsInAlarm src/Tests.st:26 [0ms]
        reason   : ASSERT_EQUAL failed: expected 3, actual 2
    1 passed, 1 failed, 0 errors (5761ms)
    ```

    Chiller 1 at 8 °C no longer alarms. Change it back afterwards.
- Pass a compressor's health to the mediator: an input per compressor, and a test that a compressor
  out of service shifts the load to the next.

## Reference

- Patterns used: [Composite](../../../docs/guides/oop-concepts-in-st.md#composite),
  [Observer](../../../docs/guides/oop-concepts-in-st.md#observer) and
  [Mediator](../../../docs/guides/oop-concepts-in-st.md#mediator), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [IMPLEMENTS](../../../docs/guides/oop-concepts-in-st.md#implements),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- What the example leaves out: the compressors' health (the plant passes TRUE for all three), a
  subscriber list that changes at run time, a demand limit from the utility, defrost cycles, and
  separate low- and medium-temperature circuits; the maintenance list keeps 32 work items and
  nothing reads it back.
- When not to use this: one room on one compressor, where an `IF` is shorter, or a rack whose own
  controller already stages the compressors.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interfaces, the room and the cluster, the subscribers, the bus, the mediator, the plant and
  `Main`, and `oop/src/Tests.st`, the OOP project. The OOP project's `io.toml` declares a Modbus TCP
  device (unit 70 at `127.0.0.1:1505`) and an MQTT broker at `127.0.0.1:1883`, and switches the
  three compressors off in its safe state; its `runtime.toml` exposes
  `Plant.RunningCompressorCount`, `Plant.FreezerDemand`, `Plant.ChillerDemand` and
  `Plant.AlarmCount` over OPC UA.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Plant.Freezer1TempRaw` | `%IW2` | IN |
| `Plant.Freezer2TempRaw` | `%IW4` | IN |
| `Plant.Chiller1TempRaw` | `%IW6` | IN |
| `Plant.Chiller2TempRaw` | `%IW8` | IN |
| `Plant.Freezer1Door` | `%IX0.0` | IN |
| `Plant.Freezer2Door` | `%IX0.1` | IN |
| `Plant.Chiller1Door` | `%IX0.2` | IN |
| `Plant.Chiller2Door` | `%IX0.3` | IN |
| `Plant.Compressor1Out` | `%QX0.0` | OUT |
| `Plant.Compressor2Out` | `%QX0.1` | OUT |
| `Plant.Compressor3Out` | `%QX0.2` | OUT |
| `Plant.AlarmOut` | `%QX0.3` | OUT |
