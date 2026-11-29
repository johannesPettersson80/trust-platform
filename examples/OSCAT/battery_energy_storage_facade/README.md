# Battery Energy Storage Cabinet: Facade and Observer

A grid-tied battery storage cabinet integrates a battery rack, an inverter, a fire detection input
and an alarm fan-out to a historian and MQTT. Run the classic version and the OOP version of the
cabinet and read how the OOP version puts one cabinet object in front of its parts and routes the
fire alarm to its subscribers. You learn the Facade and Observer patterns in Structured Text, and
why an alarm is raised once per trip.

## What you learn

- Facade: `EnergyStorageCabinet` gives the caller one object and one record, `BessSnapshot`, and
  keeps the rack, the inverter and the alarm bus inside, so they can change without the caller.
- Observer: `BessAlarmBus` calls every subscriber it holds, `IBessAlarmSubscriber`, when the cabinet
  publishes an alarm; a new consumer is a new subscriber, not a new line in the cabinet.
- An alarm belongs to a trip: the fire alarm is raised when the input turns unhealthy, not again in
  every scan while it stays so, and a held enable command does not restart the cabinet after a
  trip.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's test:

    ```bash
    trust-dev test --project examples/OSCAT/battery_energy_storage_facade/non-oop
    ```

    ```text
    Running 1 ST test(s) in examples/OSCAT/battery_energy_storage_facade/non-oop
    PASS [1/1] TEST_PROGRAM::ClassicBessHandlesFireInline (src/Tests.st) [0ms]
    1 passed, 0 failed, 0 errors (5729ms)
    ```

2. Read the classic cabinet, `ClassicBessCabinet` in `non-oop/src/Main.st`. One `Update` method
   owns everything: on an unhealthy fire input it disables the cabinet, isolates it and zeroes the
   power, and counts the alarm and marks it for MQTT once per trip; otherwise, when enabled, it
   limits the grid's power command to ±250 kW.

    ```st
    IF NOT FireInputHealthy THEN
        EnabledValue := FALSE;
        FireIsolatedValue := TRUE;
        PowerCommandValue := REAL#0.0;
        IF NOT FireTrippedValue THEN
            AlarmCountValue := AlarmCountValue + INT#1;
            MqttPublishReadyValue := TRUE;
        END_IF;
        FireTrippedValue := TRUE;
    ```

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/battery_energy_storage_facade/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/battery_energy_storage_facade/oop
    PASS [1/8] TEST_PROGRAM::BessFacadeExposesCabinetSnapshot (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::BessObserverPublishesFireAlarm (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::BessFacadeLifecycleTracksEnableDisableAcrossScans (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::BessInverterClampsPowerCommandAtRails (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::BessRackClampsStateOfChargeToValidRange (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::BessAlarmBusFansOutToAllSubscribers (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::BessFacadeAlarmCountAccumulatesAcrossFireTrips (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::BessInverterRequiresEnableForPowerCommand (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (6248ms)
    ```

4. Read the keystone, `EnergyStorageCabinet.Update` in `oop/src/Main.st`. It tells its parts what
   to do and gives the caller one record:

    ```st
    Rack.Update(StateOfChargePct := StateOfChargePct);
    SnapshotValue.StateOfChargePct := Rack.StateOfChargePct;
    IF NOT FireInputHealthy THEN
        Disable();
        SnapshotValue.FireIsolated := TRUE;
        IF NOT FireTrippedValue THEN
            AlarmBus.Publish(AlarmClass := BYTE#3, AlarmCode := WORD#16#A701);
        END_IF;
        FireTrippedValue := TRUE;
    ELSE
        FireTrippedValue := FALSE;
        SnapshotValue.FireIsolated := FALSE;
        Inverter.Command(Enabled := EnabledValue, PowerKw := GridPowerCommandKw);
    END_IF;
    ```

    The rack limits the state of charge to 0 to 100 %, the inverter limits the power to ±250 kW and
    needs to be enabled, and the bus calls the historian, which counts the alarms, and the MQTT
    subscriber, which marks a message ready.

5. Read `BessFacadeAlarmCountAccumulatesAcrossFireTrips` in `oop/src/Tests.st`. A healthy scan
   counts no alarm; the first unhealthy scan counts one; after a healthy scan, the next unhealthy
   one counts a second; a scan that stays unhealthy counts none; and a healthy scan followed by an
   unhealthy one counts the third.

## What happened

**One object in front.** The caller of the OOP cabinet, `Main`, sees `Initialize`, `Enable`,
`Disable`, `Update` and the `BessSnapshot` it returns: ready, state of charge, power command, alarm
count and fire isolation. It never reaches the rack, the inverter or the bus. Replacing the inverter
with another family's is a new function block behind `Inverter.Command`, and the caller does not
change. In the classic version the same fields live beside the cabinet's scratch values, with no
boundary.

**Alarms to subscribers.** `Initialize` gives the bus its two subscribers, and `Publish` calls
`OnAlarm` on each. A cloud telemetry adapter would be a third function block that implements
`IBessAlarmSubscriber`; the cabinet's body stays as it is.

**One alarm per trip.** The cabinet remembers whether the fire input was unhealthy in the last call,
`FireTrippedValue`, and publishes the alarm only when it turns unhealthy. A fire that lasts a minute
is one alarm, not one in every 100 ms scan. `Main` enables the cabinet on the rising edge of
`EnableCommand`, so an operator who holds the command does not restart the cabinet when the fire
input recovers: a new command is needed. Both programs set their objects up once, in their first
scan.

```mermaid
sequenceDiagram
    participant Main
    participant C as EnergyStorageCabinet
    participant R as Rack (BatteryRack)
    participant I as Inverter (InverterUnit)
    participant B as AlarmBus (BessAlarmBus)
    participant H as Historian
    participant M as Mqtt
    Main->>C: Update(StateOfChargePct, GridPowerCommandKw, FireInputHealthy)
    C->>R: Update(StateOfChargePct)
    alt the fire input turns unhealthy
        C->>C: Disable()
        C->>B: Publish(AlarmClass := 3, AlarmCode := 16#A701)
        B->>H: OnAlarm(...)
        B->>M: OnAlarm(...)
    else the fire input stays unhealthy
        C->>C: Disable(), no new alarm
    else healthy
        C->>I: Command(Enabled, PowerKw := GridPowerCommandKw)
    end
    C-->>Main: BessSnapshot
```

## Try it yourself

- Raise the alarm in every unhealthy scan again: in `oop/src/Main.st`, change
  `IF NOT FireTrippedValue THEN` to `IF TRUE THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/battery_energy_storage_facade/oop
    ```

    ```text
    FAIL [7/8] TEST_PROGRAM::BessFacadeAlarmCountAccumulatesAcrossFireTrips src/Tests.st:163 [0ms]
        reason   : ASSERT_EQUAL failed: expected 2, actual 3
    7 passed, 1 failed, 0 errors (6229ms)
    ```

    The scan that stays unhealthy now counts a third alarm for the same trip. Change it back
    afterwards.
- Add a cloud telemetry subscriber: a function block that implements `IBessAlarmSubscriber`, a
  third slot in `BessAlarmBus` and a third parameter of `Subscribe`.
- Clamp the power by the state of charge: refuse to discharge below 10 % and to charge above 90 %,
  in `InverterUnit.Command` or in the cabinet, and add a test of each limit.

## Reference

- Patterns used: [Facade](../../../docs/guides/oop-concepts-in-st.md#facade) and
  [Observer](../../../docs/guides/oop-concepts-in-st.md#observer), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [IMPLEMENTS](../../../docs/guides/oop-concepts-in-st.md#implements),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- What the example leaves out: rack temperatures and HVAC (the rack has no temperature input),
  alarm classes other than fire (class 3, code `16#A701`), acknowledgement and retries of the
  subscribers, inverter telemetry beyond the power command, and limits of the power by the state of
  charge.
- When not to use this: a storage cabinet with one inverter and one alarm channel that will not
  grow, a test rig where reading flat fields is enough, or an alarm path that stays one MQTT topic.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the record, the interface, the subscribers, the bus, the rack, the inverter, the cabinet and
  `Main`, and `oop/src/Tests.st`, the OOP project. The OOP project's `io.toml` declares a Modbus TCP
  device (unit 140 at `127.0.0.1:1509`) and an MQTT broker at `127.0.0.1:1883`, and its safe
  state disables the inverter and isolates the cabinet, as an unhealthy fire input does; its
  `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Cabinet.EnableCommand` | `%IX0.0` | IN |
| `Cabinet.FireInputHealthy` | `%IX0.1` | IN |
| `Cabinet.SocRaw` | `%IW2` | IN |
| `Cabinet.GridCommandRaw` | `%IW4` | IN |
| `Cabinet.InverterEnableOut` | `%QX0.0` | OUT |
| `Cabinet.FireIsolateOut` | `%QX0.1` | OUT |
