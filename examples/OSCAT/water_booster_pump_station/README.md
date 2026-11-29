# Water Booster Pump Station: Lead, Lag and Alarms

A booster station keeps a district's water pressure at 4.5 bar with three pumps on variable-speed
drives: one leads, a second joins when the demand is more than one pump can meet, and the third
stands by. Run the classic version, one function block around OSCAT's `CTRL_PID` and `ONTIME`, and
the OOP version, in which a mediator decides which pumps run and an alarm bus tells its
subscribers, and watch tests in simulated time stage the pumps, rotate the lead and stop on a dry
run. You learn how a station shares the wear between its pumps, why a lag pump starts and stops
only after a delay, and why an alarm is raised once, not in every scan.

## What you learn

- The lead is the healthy pump with the fewest run seconds, chosen at each start and kept while it
  runs: choosing it in every scan would swap the pumps whenever one counter passes another.
- The lag pump starts when the lead has run at 95 % or more for 10 s, and stops when the speed has
  been at 40 % or less for 10 s: the delays keep it from starting and stopping with every change in
  demand.
- An alarm is raised on its rising edge, once per occurrence: this example used to publish it in
  every scan while the suction pressure was missing.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 20 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/water_booster_pump_station/non-oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/water_booster_pump_station/non-oop
    PASS [1/3] TEST_PROGRAM::ClassicBoosterHoldsThePressureAndStagesTheLag (src/Tests.st) [8ms]
    PASS [2/3] TEST_PROGRAM::ClassicBoosterRotatesTheLeadAtTheNextStart (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::ClassicBoosterReplacesAFaultedLeadAndStopsOnADryRun (src/Tests.st) [2ms]
    3 passed, 0 failed, 0 errors (7024ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicBoosterStation` picks the lead at a
   start, or when the lead faults:

    ```st
    IF NOT WasEnabled OR NOT PumpHealthy(LeadPump, Pump1Fault, Pump2Fault, Pump3Fault) THEN
        LeadPump := FewestRunSeconds(NOT Pump1Fault, NOT Pump2Fault, NOT Pump3Fault,
                                     Pump1Seconds, Pump2Seconds, Pump3Seconds, INT#0);
    ```

    `CTRL_PID` sets the shared speed from the header pressure, two `TON` timers stage the lag pump,
    and `ONTIME` counts each pump's run seconds in counters that belong to `Main`, the place to
    keep them over a restart. The function `FewestRunSeconds` picks the healthy pump with the
    fewest run seconds, a tie going to the lower number.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/water_booster_pump_station/oop
    ```

    ```text
    Running 6 ST test(s) in examples/OSCAT/water_booster_pump_station/oop
    PASS [1/6] TEST_PROGRAM::BoosterHoldsThePressureAndStagesTheLag (src/Tests.st) [10ms]
    PASS [2/6] TEST_PROGRAM::BoosterRotatesTheLeadAtTheNextStart (src/Tests.st) [1ms]
    PASS [3/6] TEST_PROGRAM::BoosterReplacesAFaultedLeadAndStopsOnADryRun (src/Tests.st) [3ms]
    PASS [4/6] TEST_PROGRAM::BoosterPumpDriveRunsOnlyWhileHealthy (src/Tests.st) [0ms]
    PASS [5/6] TEST_PROGRAM::BoosterPumpDriveCountsItsRunSeconds (src/Tests.st) [1ms]
    PASS [6/6] TEST_PROGRAM::BoosterAlarmBusCallsEverySubscriber (src/Tests.st) [0ms]
    6 passed, 0 failed, 0 errors (11421ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. Each `PumpDrive` counts its own run seconds with the
   OSCAT OOP library's `OntimeMeter`. `LeadLagMediator` knows the pumps only as `IPump`, holds
   them in an array, and in every scan gives each pump `Run` or `Stop`, once:

    ```st
    FOR Index := INT#1 TO INT#3 DO
        IF Index = LeadValue OR Index = LagValue THEN
            Pumps[Index].Run(SpeedReference := SpeedReference);
        ELSE
            Pumps[Index].Stop();
        END_IF;
    END_FOR;
    ```

    `AlarmBus` calls every subscriber it has, known only as `IAlarmSubscriber`: a historian that
    counts the alarms and keeps their codes in a `DwordFifo32`, and an MQTT subscriber that holds
    the last code, which `Main` puts out on `%QW4`. `BoosterStation` holds the pumps, the mediator,
    the bus and the library's `PidController`, and publishes an alarm on the rising edge of a dry
    run (`16#A201`) or of a start without a healthy pump (`16#A202`). `Main` sets the station up in
    its first scan.

5. Read `BoosterHoldsThePressureAndStagesTheLag` at the start of `oop/src/Tests.st`. Its
   `HeaderModel` is the tests' simulated header: the pressure settles, with a time constant of 2 s,
   towards 0.07 bar per % of the running pumps' summed speeds, less what the consumers draw. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` the test runs for 1,800 cycles,
   180 s of simulated time: a draw of 1.5 bar for 60 s, then 3 bar, then 1 bar.

## What happened

**One pump, then two.** Pump 2, with the fewest run seconds, leads and holds 4.5 bar alone at
85.71 %, as 0.07 × 85.71 − 1.5 = 4.5. At a draw of 3 bar one pump cannot hold 4.5 bar: the speed
reaches 95 % in cycle 632, and 10 s later, in cycle 732, the lag starts, pump 3, which has fewer
run seconds than pump 1. The two hold 4.5 bar at 53.57 %. At 1 bar their speed falls to 40 % in
cycle 1286, and the lag stops in cycle 1386; pump 2 holds the header alone at 78.5 % at 180 s. Every
one of these cycles was worked out from the station's and the header's equations before the test
ran. This example used to set the station up again in every scan, which emptied the historian in
every scan, and it put out only the lead pump: a lag pump never reached its drive.

**The wear is shared at the next start.** The run seconds count: pump 2 ran 179.9 s, counted as
179 s, and pump 3 65.4 s, counted as 65 s. They used to stay at the hours the pumps were configured
with, so the lead never changed. In the rotation test pump 2's counter passes pump 3's after 6 s,
and pump 2 keeps the lead until the stop; at the next start pump 3 leads. The first Try-it picks
the lead in every scan, and in 10 s the pumps swap four times, each time one counter passes the
other.

**Faults and a dry run.** A faulted lead is replaced in the same scan. Without suction pressure
every pump stops, and the alarm is raised once: the second Try-it publishes it in every scan, and
the historian has 11 alarms after 11 scans. When the suction is back the station starts again by
itself, and with all three pumps faulted it raises the second alarm, also once.

```mermaid
sequenceDiagram
    participant Main
    participant S as Station (BoosterStation)
    participant C as Controller (PidController)
    participant M as Mediator (LeadLagMediator)
    participant P as Pumps (IPump)
    participant B as Alarms (AlarmBus)
    Main->>S: Update(inputs, header pressure, 4.5 bar)
    S->>C: Update(pressure, 4.5)
    C-->>S: the speed
    S->>M: Update(enabled, speed)
    M->>P: Run(speed) for the lead and the lag, Stop() for the others
    S->>B: Publish(code) on a new alarm
    B->>B: OnAlarm(code) for each subscriber
```

## Try it yourself

- Pick the classic lead in every scan: in `non-oop/src/Main.st`, change
  `IF NOT WasEnabled OR NOT PumpHealthy(LeadPump, Pump1Fault, Pump2Fault, Pump3Fault) THEN` to
  `IF Enabled THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/water_booster_pump_station/non-oop
    ```

    ```text
    FAIL [2/3] TEST_PROGRAM::ClassicBoosterRotatesTheLeadAtTheNextStart src/Tests.st:107 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0, actual 4 (cycle 100, t = T#9900ms)
    2 passed, 1 failed, 0 errors (6988ms)
    ```

    The lead changed four times while the station ran. Change it back afterwards.
- Publish the dry-run alarm in every scan: in `oop/src/Main.st`, change `IF DryRunEdge.Q THEN` to
  `IF DryRun THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/water_booster_pump_station/oop
    ```

    ```text
    FAIL [3/6] TEST_PROGRAM::BoosterReplacesAFaultedLeadAndStopsOnADryRun src/Tests.st:150 [2ms]
        reason   : ASSERT_EQUAL failed: expected 1, actual 11 (cycle 410, t = T#40900ms)
    5 passed, 1 failed, 0 errors (11393ms)
    ```

    The historian fills with the same alarm. Change it back afterwards.
- Give the station a fourth pump: one more `PumpDrive`, a larger array in the mediator, and its
  number in `Bind`. Work out which pump becomes the lag at 3 bar if the fourth has 10 hours.

## Reference

- Patterns used: [mediator](../../../docs/guides/oop-concepts-in-st.md#mediator) and
  [observer](../../../docs/guides/oop-concepts-in-st.md#observer), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: keeping the run seconds over a restart (declare them `RETAIN` and
  turn retain on in `runtime.toml`), a delay before the restart after a dry run, filtering the
  pressure transmitter, pump faults as alarms of their own, and acknowledging alarms.
- When not to use this: a station whose pump supplier delivers its own cascade controller, or a
  single pump on a pressure switch.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interfaces, the pump, the subscribers, the bus, the mediator, the station and `Main`, and
  `oop/src/Tests.st`, the OOP project; each `Tests.st` holds the simulated header. The OOP
  project's `io.toml` declares a Modbus TCP device at `127.0.0.1:1504` and an MQTT broker at
  `127.0.0.1:1883`, whose driver publishes the outputs, and its safe state stops all three pumps
  at speed 0; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Station.StartCommand` | `%IX0.0` | IN |
| `Station.SuctionOk` | `%IX0.1` | IN |
| `Station.Pump1Fault` | `%IX0.2` | IN |
| `Station.Pump2Fault` | `%IX0.3` | IN |
| `Station.Pump3Fault` | `%IX0.4` | IN |
| `Station.HeaderPressureRaw` | `%IW2` | IN |
| `Station.Pump1Enable` | `%QX0.0` | OUT |
| `Station.Pump2Enable` | `%QX0.1` | OUT |
| `Station.Pump3Enable` | `%QX0.2` | OUT |
| `Station.AlarmOut` | `%QX0.3` | OUT |
| `Station.SpeedCommandRaw` | `%QW2` | OUT |
| `Station.AlarmCodeOut` | `%QW4` | OUT |
