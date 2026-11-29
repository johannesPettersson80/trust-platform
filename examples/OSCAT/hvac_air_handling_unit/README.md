# Air Handling Unit: Hold the Supply Temperature, Protect the Coil

An air handling unit blows outdoor air through a heating coil into a building, and its controller
holds the temperature of that supply air with the heating valve. Run the classic version, one
function block around OSCAT's `CTRL_PI`, and the OOP version, a strategy per operating mode around
the OSCAT OOP library's `PiController`. Then watch tests in simulated time hold the supply
temperature in comfort and in economy, trip the freeze stat, raise smoke and fail the fan. You learn
why a PI controller reaches its setpoint where a proportional one does not, why one controller
serves every mode, and why a tripped freeze stat must stop the fan.

## What you learn

- A PI controller holds the supply at its setpoint: its integral part keeps moving the valve until
  no error is left. This example controlled with the proportional part alone, with a deadband that
  shut the valve inside it. On the coil the tests play, its supply would settle at 18 °C in comfort
  and at 14.8 °C in economy, against a setpoint of 21 °C.
- One controller serves every mode, so a change of mode moves only the setpoint. Each strategy names
  its setpoint, whether the fan runs, and how the heating valve follows the controller.
- A tripped freeze stat stops the fan and closes the outdoor air damper, so that no more freezing
  air crosses the coil, and opens the heating valve fully, even during a smoke shutdown. This
  example's fan blew on through a tripped freeze stat, and a smoke alarm kept its valve shut. Each
  alarm holds until a reset once its cause has gone. This example's OOP alarms held until the PLC
  restarted and its classic ones not at all, and its classic program had no inputs or outputs.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/hvac_air_handling_unit/non-oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/hvac_air_handling_unit/non-oop
    PASS [1/3] TEST_PROGRAM::ClassicAhuHoldsTheSupplyTemperatureInBothModes (src/Tests.st) [5ms]
    PASS [2/3] TEST_PROGRAM::ClassicAhuShutsDownAndHoldsItsAlarms (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::ClassicAhuKeepsTheValveOpenInFrost (src/Tests.st) [0ms]
    3 passed, 0 failed, 0 errors (5588ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `AhuClassic` holds the supply temperature with
   OSCAT's PI controller, 5 % of valve for each kelvin of error and an integral gain of 0.5 % per
   kelvin and second, an integral time of 10 s:

    ```st
    Heating(ACT := SupplyTemp, SET_POINT := Target, KP := REAL#5.0, KI := REAL#0.5, LL := LowLimit, LH := REAL#100.0, RST := NOT FanEnable);
    ```

    The target is the scheduled setpoint in comfort and 4 K lower in economy, `ModeRequest` 1. Below
    -5 °C outdoors the low limit is 20 %, so the valve never shuts while freezing air crosses the
    coil. The smoke, freeze stat and fan alarms each hold until a reset, and the controller restarts
    afresh when the fan does.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/hvac_air_handling_unit/oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/hvac_air_handling_unit/oop
    PASS [1/3] TEST_PROGRAM::AhuHoldsTheSupplyTemperatureInBothModes (src/Tests.st) [5ms]
    PASS [2/3] TEST_PROGRAM::AhuShutsDownAndHoldsItsAlarms (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::AhuKeepsTheValveOpenInFrost (src/Tests.st) [0ms]
    3 passed, 0 failed, 0 errors (9375ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `EcoStrategy`, `ComfortStrategy` and
   `FrostProtectStrategy` implement `IAhuStrategy`, and `AhuController` asks the active one for the
   fan and the setpoint of its one `PiController`, which wraps `CTRL_PI`:

    ```st
    FanEnableValue := ActiveStrategy.RunsFan AND NOT SmokeAlarmValue AND NOT FanAlarmValue;
    ControllerOutput := Heating.Update(Actual := SupplyTemp, Target := ActiveStrategy.SupplySetpoint(ScheduledSetpoint := SupplySetpoint));
    ```

    Frost protection is the strategy while the freeze stat's alarm holds: its fan stands and its
    heating valve is fully open. `Main` sets the unit up in its first scan.

5. Read `AhuHoldsTheSupplyTemperatureInBothModes` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}`, the task's cycle, and `TEST_FINISHED()`, it runs for 1200
   cycles, 120 s of simulated time. It plays the unit: the supply air settles towards the outdoor
   temperature plus 0.3 K for each percent of the heating valve, with a time constant of 10 s, and it
   is 0 °C outdoors.

## What happened

**The setpoint, in both modes.** In comfort the supply reaches 21.0 °C by cycle 600, with the valve
at 70.0 %: what the coil needs for 21 K above the outdoor air at 0.3 K per percent. Economy from
cycle 601 lowers the setpoint by 4 K. In that scan only the proportional part moves, by 5 %/K ×
-4 K, and the valve drops to 49.9 %; a controller of each mode's own would have started from nothing.
By cycle 1200 the supply holds 17.0 °C with the valve at 56.7 %. The first Try-it takes the integral
part out, and the supply stops at 12.6 °C.

**Shutdowns that hold.** The second test runs in comfort with the supply at 20 °C.
- The freeze stat trips in cycle 10: the fan stops, the outdoor air damper closes, the heating valve
  opens fully, and the alarm is 16#A102. The stat is clear again from cycle 20, but the shutdown
  holds until the reset in cycle 30. The controller starts afresh with the fan: 5.05 % in cycle 30,
  the proportional part of 5 %/K × 1 K and the first integral step.
- Smoke from cycle 40 stops the fan with the valve shut, 16#A100. The freeze stat trips again in
  cycles 45 to 47 and opens the valve fully even so. A reset in cycle 50, with the smoke still there,
  clears only the frost alarm; the reset in cycle 61, after the smoke has gone, starts the fan again.
- A fan fault in cycles 70 to 74 stops the fan, 16#A101, until a reset.

The second Try-it keeps the fan running in frost protection, as this example did.

**A valve that stays open in frost.** With the supply at 30 °C, above its setpoint, the controller
would shut the valve. At -10 °C outdoors it stays at 20.0 %; at 0 °C it shuts.

```mermaid
stateDiagram-v2
    [*] --> Comfort
    Comfort --> Economy: mode request 1
    Economy --> Comfort: any other request
    Comfort --> FrostProtect: freeze stat trips
    Economy --> FrostProtect: freeze stat trips
    FrostProtect --> Comfort: reset once the stat is clear, back to the requested mode
```

## Try it yourself

- Take the integral part out of the classic controller: in `non-oop/src/Main.st`, change
  `KI := REAL#0.5` to `KI := REAL#0.0` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/hvac_air_handling_unit/non-oop
    ```

    ```text
    FAIL [1/3] TEST_PROGRAM::ClassicAhuHoldsTheSupplyTemperatureInBothModes src/Tests.st:24 [2ms]
        reason   : ASSERT_NEAR failed: expected 21, actual 12.599981307983398, delta 0.05000000074505806, diff 8.400018692016602 (cycle 600, t = T#59900ms)
    FAIL [2/3] TEST_PROGRAM::ClassicAhuShutsDownAndHoldsItsAlarms src/Tests.st:79 [0ms]
        reason   : ASSERT_NEAR failed: expected 5.050000190734863, actual 5, delta 0.0010000000474974513, diff 0.05000019073486328 (cycle 30, t = T#2900ms)
    1 passed, 2 failed, 0 errors (5661ms)
    ```

    With the proportional part alone, the valve opens only as far as the error asks: the supply
    settles where 5 % per kelvin of error just holds it, 12.6 °C, and after the restart in the second
    test the valve gets no integral step. Change it back afterwards.
- Keep the fan running in frost protection, as this example did: in `oop/src/Main.st`, change
  `RunsFan := FALSE;` to `RunsFan := TRUE;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/hvac_air_handling_unit/oop
    ```

    ```text
    FAIL [2/3] TEST_PROGRAM::AhuShutsDownAndHoldsItsAlarms src/Tests.st:72 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 10, t = T#900ms)
    2 passed, 1 failed, 0 errors (9213ms)
    ```

    The fan blows freezing air across the coil that the freeze stat has just found too cold. Change
    it back afterwards.
- Work out the valve that holds 17 °C in economy when it is -3 °C outdoors, on the coil the tests
  play.

## Reference

- Patterns used: [strategy](../../../docs/guides/oop-concepts-in-st.md#strategy), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out:
  - cooling, heat recovery and mixing dampers;
  - proving the airflow after the fan starts;
  - warming the coil before a start in winter;
  - the time schedule that picks the mode, and a supply setpoint that follows the outdoor or the
    room temperature.
- When not to use this: a packaged unit whose own controller runs it, where the PLC only sends the
  mode and the setpoint.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the strategy interface, the strategies, the controller and `Main`, and `oop/src/Tests.st`, the OOP
  project. Both programs read the temperatures in tenths of a degree and write the heating valve in
  percent. Both `io.toml` files declare a Modbus TCP device at `127.0.0.1:1503` (unit 7) and an MQTT
  broker at `127.0.0.1:1883`, and their safe state stops the fan, closes the outdoor air damper and
  opens the heating valve fully against frost;
  the OOP project's `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Ahu.ModeRequest` | `%IW2` | IN |
| `Ahu.OutdoorTempRaw` | `%IW4` | IN |
| `Ahu.SupplyTempRaw` | `%IW6` | IN |
| `Ahu.SmokeClear` | `%IX0.0` | IN |
| `Ahu.FreezeStatClear` | `%IX0.1` | IN |
| `Ahu.SupplyFanHealthy` | `%IX0.2` | IN |
| `Ahu.AlarmReset` | `%IX0.3` | IN |
| `Ahu.HeatingValveRaw` | `%QW2` | OUT |
| `Ahu.SupplyFanEnable` | `%QX0.0` | OUT |
| `Ahu.FireAlarmRelay` | `%QX0.1` | OUT |
| `Ahu.OutdoorDamperOpen` | `%QX0.2` | OUT |
