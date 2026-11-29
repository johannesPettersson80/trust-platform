# Boiler Room Heating Plant: Facade and Observer

A district-heating boiler room runs two gas boilers in lead and lag, watches three permissives (gas
pressure, low water and the emergency stop), computes its supply setpoint from the outdoor
temperature and sends each alarm to a historian and to MQTT. Run the classic version and the OOP
version of the boiler room and read how the OOP version puts one station object in front of the
boilers, the filters and the alarm bus. You learn the Facade and Observer patterns in Structured
Text, how a trip stops a plant until a new start, and how to test a filter's response in simulated
time.

## What you learn

- Facade: `BoilerStation` gives its caller `Start`, `Stop`, `Update` and one record,
  `BoilerStationStatus`, and keeps the boilers, the filters, the deviation alarm and the alarm bus
  inside.
- Observer: `BoilerAlarmBus` calls every subscriber it holds, `IBoilerAlarmSubscriber`, when the
  station raises an alarm; the historian counts the alarms and keeps the highest class, and the
  MQTT subscriber marks a message ready.
- A trip of a permissive stops both boilers and raises one alarm, however long it lasts, and the
  plant fires again only after a new start. An alarm with a hysteresis band clears when the value
  returns inside the band, so it can raise again.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 20 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/boiler_room_heating_plant/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/boiler_room_heating_plant/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicBoilerRoomSelectsLeadAndLagInline (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicBoilerRoomCountsOneAlarmPerTripAndStaysStopped (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5703ms)
    ```

2. Read the classic boiler room, `ClassicBoilerRoom` in `non-oop/src/Main.st`. One `Update` method
   checks the permissives, picks the boiler with fewer running hours as the lead, flags the lag
   boiler above 60 % demand, and on a trip stops the room and counts the alarm once:

    ```st
    IF NOT StatusValue.OverallReady THEN
        RunningCommand := FALSE;
        IF NOT PermissivesTrippedValue THEN
            AlarmCountValue := AlarmCountValue + INT#1;
            HighestClassValue := BYTE#3;
            MqttPublishReadyValue := TRUE;
        END_IF;
    ```

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/boiler_room_heating_plant/oop
    ```

    ```text
    Running 11 ST test(s) in examples/OSCAT/boiler_room_heating_plant/oop
    PASS [1/11] TEST_PROGRAM::BoilerStationFacadeReturnsStableSnapshot (src/Tests.st) [0ms]
    PASS [2/11] TEST_PROGRAM::BoilerAlarmBusFansOutToHistorianAndMqtt (src/Tests.st) [0ms]
    PASS [3/11] TEST_PROGRAM::BoilerStationSnapshotTracksScanStateChanges (src/Tests.st) [0ms]
    PASS [4/11] TEST_PROGRAM::BoilerStationStopBlocksFiringEvenWithDemand (src/Tests.st) [0ms]
    PASS [5/11] TEST_PROGRAM::BoilerStationLowWaterTripsClassAAlarm (src/Tests.st) [0ms]
    PASS [6/11] TEST_PROGRAM::BoilerStationEStopTripsClassAAlarm (src/Tests.st) [0ms]
    PASS [7/11] TEST_PROGRAM::BoilerStationHandlesMultipleSimultaneousAlarms (src/Tests.st) [0ms]
    PASS [8/11] TEST_PROGRAM::BoilerStationLowDemandDoesNotActivateLagBoiler (src/Tests.st) [0ms]
    PASS [9/11] TEST_PROGRAM::BoilerStationStartIsOneShotInitialization (src/Tests.st) [0ms]
    PASS [10/11] TEST_PROGRAM::BoilerStationTripRaisesOneAlarmAndNeedsANewStart (src/Tests.st) [0ms]
    PASS [11/11] TEST_PROGRAM::BoilerStationDeviationAlarmClearsAndRaisesAgain (src/Tests.st) [2ms]
    11 passed, 0 failed, 0 errors (9651ms)
    ```

4. Read the keystone, `BoilerStation.Update` in `oop/src/Main.st`. It filters the temperatures,
   computes the setpoint, and then handles the permissives:

    ```st
    PermissivesOk := GasPressureOk AND LowWaterOk AND EStopHealthy;
    StatusValue.OverallReady := PermissivesOk AND RunningCommand;

    IF NOT PermissivesOk THEN
        Stop();
        IF NOT PermissivesTrippedValue THEN
            AlarmBus.Publish(AlarmClass := BYTE#3, AlarmCode := WORD#16#A101);
        END_IF;
        PermissivesTrippedValue := TRUE;
    ELSE
        PermissivesTrippedValue := FALSE;
    ```

    With the permissives healthy and the station started, the lead boiler fires at the demand and,
    above 60 % demand, the lag boiler fires too, at the demand less 40 %. At the end of `Update` the
    deviation alarm compares the setpoint with the filtered supply temperature and publishes once
    when it trips:

    ```st
    Deviation := ABS(CalculatedSetpoint - FilteredSupply);
    IF SupplyDeviationAlarm.Update(MeasuredValue := Deviation) THEN
        IF NOT DeviationAlarmValue THEN
            AlarmBus.Publish(AlarmClass := BYTE#2, AlarmCode := WORD#16#B201);
        END_IF;
        DeviationAlarmValue := TRUE;
    ELSE
        DeviationAlarmValue := FALSE;
    END_IF;
    ```

5. Read `BoilerStationDeviationAlarmClearsAndRaisesAgain` at the end of `oop/src/Tests.st`. Its
   attribute `{attribute 'test_cycle' := 'T#100ms'}` and its call of `TEST_FINISHED()` make it run
   once per 100 ms cycle in simulated time, so the filters see time pass. The supply falls from
   70 to 40 °C at 1 s, returns at 10 s and falls again at 20 s; at 30 s the test checks that the two
   falls raised two alarms.

## What happened

**One object in front.** `Main` sees the station's `Start`, `Stop` and `Update` and the record it
returns: ready, lead boiler and its load, lag boiler, supply temperature and setpoint, alarm count,
highest alarm class and gas meter. It never reaches a boiler, a filter or the bus. A third boiler
would be a third `BoilerUnit` inside the station; `Main` would not change. The classic version keeps
lead and lag, permissives and alarm counting in one method, and leaves out the setpoint and the
deviation alarm, which would add more branches to that method.

**Alarms to subscribers.** `Initialize` subscribes the historian and the MQTT subscriber, and
`Publish` calls `OnAlarm` on each. `ActiveAlarmCount` is the historian's count of the alarms
raised, not of the alarms active now: it stays at 1 after a fault clears. `Main` turns it into
`AlarmOut`, which stays on after the first alarm, as the example has no acknowledgement.

**A trip stops the plant.** A failed permissive calls `Stop`, which stops both boilers and clears
the run command, and the alarm is published only when the permissives turn bad. When they return
the station stays stopped: `Main` starts it on a new press of `StartCommand`, not while the command
is held. `Stop` also sets the record's lead load to 0 and its lag flag to FALSE, because `Main`
drives the boilers' enable outputs from them: `LeadBoilerEnable` is the lead load above 0 and
`LagBoilerEnable` the lag flag.

**An alarm band that re-arms.** The deviation alarm trips when the supply is more than 15 K from
the setpoint and clears when it comes within 10 K. The setpoint is 70 °C at 0 °C outside, 1 K lower
for each kelvin warmer, between 45 and 85 °C. The supply passes a 2 s first-order filter and the
outdoor temperature a 10 s one; OSCAT's filter follows the PLC's time, which is why the test runs
in simulated time. Both programs set their objects up once, in their first scan.

```mermaid
sequenceDiagram
    participant Main
    participant S as BoilerStation
    participant B as Boilers (BoilerUnit)
    participant Bus as BoilerAlarmBus
    participant H as Historian
    participant M as Mqtt
    Main->>S: Start(), on a new press of StartCommand
    Main->>S: Update(temperatures, permissives, demand)
    alt a permissive fails
        S->>B: Stop()
        S->>Bus: Publish(3, 16#A101), once per trip
        Bus->>H: OnAlarm(3, 16#A101)
        Bus->>M: OnAlarm(3, 16#A101)
    else permissives healthy and started
        S->>B: Fire(lead), Fire(lag) above 60 %
    end
    S->>Bus: Publish(2, 16#B201), when the deviation alarm trips
    S-->>Main: BoilerStationStatus
```

## Try it yourself

- Let a stopped station keep its last load: in `oop/src/Main.st`, change
  `StatusValue.LeadBoilerLoad := REAL#0.0;` to `(* StatusValue.LeadBoilerLoad := REAL#0.0; *)` and
  run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/boiler_room_heating_plant/oop
    ```

    ```text
    FAIL [4/11] TEST_PROGRAM::BoilerStationStopBlocksFiringEvenWithDemand src/Tests.st:78 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0.0, actual 80.0
    FAIL [10/11] TEST_PROGRAM::BoilerStationTripRaisesOneAlarmAndNeedsANewStart src/Tests.st:176 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0.0, actual 80.0
    9 passed, 2 failed, 0 errors (9272ms)
    ```

    After a stop and after a trip the record still reports 80 % load, so `Main` would keep the lead
    boiler's enable output on. Change it back afterwards.
- Take the band back to a low limit of 0 K: in `oop/src/Main.st`, change
  `AlarmLimits.Low := REAL#10.0;` to `AlarmLimits.Low := REAL#0.0;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/boiler_room_heating_plant/oop
    ```

    ```text
    FAIL [11/11] TEST_PROGRAM::BoilerStationDeviationAlarmClearsAndRaisesAgain src/Tests.st:218 [2ms]
        reason   : ASSERT_EQUAL failed: expected 2, actual 1 (cycle 300, t = T#29900ms)
    10 passed, 1 failed, 0 errors (9655ms)
    ```

    A deviation is never below 0 K, so the alarm never clears and the second fall raises nothing.
    The message names the cycle and the simulated time of the failed check. Change it back
    afterwards.
- Add an acknowledgement: an input that resets the historian's count, or a latched alarm output
  that an operator clears, and a test that `AlarmOut` turns off after it.

## Reference

- Patterns used: [Facade](../../../docs/guides/oop-concepts-in-st.md#facade) and
  [Observer](../../../docs/guides/oop-concepts-in-st.md#observer), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [IMPLEMENTS](../../../docs/guides/oop-concepts-in-st.md#implements),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out:
    - acknowledgement of alarms, and more than two subscribers: the bus has two slots;
    - running hours that grow: the boilers' hours are fixed in `Initialize`, so boiler 2 always
      leads;
    - burner ramps and flue gas analysis: `Fire` sets the load at once;
    - a gas meter: the record's `GasMeterReadingM3` counts the station's starts, as a stand-in for
      a meter's pulses;
    - the return temperature, which `Update` takes and does not use.
- When not to use this: one boiler, where lead and lag are not needed; one alarm consumer, where a
  direct call is simpler than a bus; a building management system that already does both.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the record, the interface, the boiler, the subscribers, the bus, the station and `Main`, and
  `oop/src/Tests.st`, the OOP project. The OOP project's `io.toml` declares a Modbus TCP device
  (unit 20 at `127.0.0.1:1504`) and an MQTT broker at `127.0.0.1:1883`, and switches both boiler
  enables off in its safe state; its `runtime.toml` exposes `BoilerRoom.LeadBoilerId`,
  `BoilerRoom.SupplySetpoint`, `BoilerRoom.ActiveAlarmCount` and `BoilerRoom.MqttPublishReady` over OPC UA,
  `Main`'s copies of the station's values.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `BoilerRoom.StartCommand` | `%IX0.0` | IN |
| `BoilerRoom.StopCommand` | `%IX0.1` | IN |
| `BoilerRoom.GasPressureOk` | `%IX0.2` | IN |
| `BoilerRoom.LowWaterOk` | `%IX0.3` | IN |
| `BoilerRoom.EStopHealthy` | `%IX0.4` | IN |
| `BoilerRoom.OutdoorTempRaw` | `%IW2` | IN |
| `BoilerRoom.SupplyTempRaw` | `%IW4` | IN |
| `BoilerRoom.LeadBoilerEnable` | `%QX0.0` | OUT |
| `BoilerRoom.LagBoilerEnable` | `%QX0.1` | OUT |
| `BoilerRoom.AlarmOut` | `%QX0.2` | OUT |
