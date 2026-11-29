# Tunnel Oven: A Zone That Reaches Its Setpoint, and Events Once

A tunnel oven bakes bread at 185 °C and pizza at 235 °C, each with its own conveyor speed, and an
overtemperature switch guards the zone. Run the classic version, one function block around OSCAT's
`CTRL_PID`, and the OOP version, in which each product's profile is a strategy and an event bus
tells its subscribers about an overtemperature, and watch tests in simulated time heat a
simulated zone. You learn why a zone needs the integral to reach its setpoint, how a profile
switch changes the setpoint and the conveyor at once, and why an event is published once.

## What you learn

- The zone needs 66 % of heat to hold 185 °C: the integral finds it. A controller with the gain
  alone, as this example had, settles where the gain's push equals what the zone loses, far below
  the setpoint.
- A strategy per product holds the setpoint and the conveyor speed; the oven's one controller
  heats to whichever profile is active, so a switch needs no second controller to take over.
- An overtemperature cuts the heat while the switch is open and is published once, on its rising
  edge: this example used to publish it in every scan, and its test pinned that.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/tunnel_oven_strategy_observer/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/tunnel_oven_strategy_observer/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicOvenWarmsUpToTheBreadSetpoint (src/Tests.st) [8ms]
    PASS [2/2] TEST_PROGRAM::ClassicOvenCutsTheHeatOnOvertemp (src/Tests.st) [8ms]
    2 passed, 0 failed, 0 errors (6578ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicTunnelOven` picks the profile's numbers
   in an `IF` and heats the zone with `CTRL_PID`:

    ```st
    ZoneControl(ACT := ZoneTemp, SET_POINT := Setpoint, SUP := REAL#0.0, OFS := REAL#0.0, M_I := REAL#0.0, MAN := FALSE,
                RST := FALSE, KP := REAL#2.0, TN := REAL#30.0, TV := REAL#0.0, LL := REAL#0.0, LH := REAL#100.0);
    ```

    The overtemperature switch sets the heat to 0, and an `R_TRIG` counts each opening once.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/tunnel_oven_strategy_observer/oop
    ```

    ```text
    Running 6 ST test(s) in examples/OSCAT/tunnel_oven_strategy_observer/oop
    PASS [1/6] TEST_PROGRAM::OvenWarmsUpToTheBreadSetpoint (src/Tests.st) [9ms]
    PASS [2/6] TEST_PROGRAM::OvenSwitchesToPizzaWhileRunning (src/Tests.st) [19ms]
    PASS [3/6] TEST_PROGRAM::OvenCutsTheHeatOnOvertempAndReportsItOnce (src/Tests.st) [10ms]
    PASS [4/6] TEST_PROGRAM::OvenPizzaProfileReportsItsNumbers (src/Tests.st) [0ms]
    PASS [5/6] TEST_PROGRAM::OvenHistorianSubscriberCountsAllEvents (src/Tests.st) [0ms]
    PASS [6/6] TEST_PROGRAM::OvenUnknownProductIdDefaultsToBread (src/Tests.st) [0ms]
    6 passed, 0 failed, 0 errors (9238ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `BreadProfile` and `PizzaProfile` implement
   `IOvenProfile`, and `TunnelOvenController` heats the zone with the OSCAT OOP library's
   `PidController` to the active profile's setpoint:

    ```st
    ZoneHeatCommandValue := Zone.Update(Actual := ZoneTemp, Target := ActiveProfile.Setpoint);
    ```

    `OvenEventBus` calls every subscriber it has, known only as `IOvenEventSubscriber`: a historian
    that counts the events and an MQTT subscriber that keeps the last code. The controller
    publishes `16#A601` on the switch's rising edge. `Main` sets the oven up in its first scan.

5. Read `OvenWarmsUpToTheBreadSetpoint` at the start of `oop/src/Tests.st`. Its `ZoneModel` is the
   tests' simulated zone: the temperature settles, with a time constant of 30 s, towards 20 °C plus
   2.5 K per % of heat. With `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` the test
   runs for 1,800 cycles, 180 s of simulated time, from a cold zone.

## What happened

**The zone reaches its setpoint.** The zone needs 66 % of heat for 185 °C, as 20 + 2.5 × 66 = 185.
The controller's integral time equals the zone's 30 s, so after its first scans at full heat it
settles near 66 %, and the zone rises with its own lag: 165.40 °C at 60 s and 184.64 °C at 180 s,
never above 185 °C. The values were worked out from the zone's and the controller's equations
before the test ran. This example used to heat in proportion to the error alone, 1.5 % per K for
bread: on this zone it would settle at 150 °C. The first Try-it takes the integral away, and the
zone stops at 157.5 °C, where 2 × (185 − T) × 2.5 + 20 = T.

**A profile switch.** From cycle 1501 the product is pizza: the conveyor goes to 55 % in the same
scan, and the same controller heats to 235 °C, where the zone needs 86 %: 234.96 °C at 360 s. In
this example each profile used to compute the heat itself with its own filter, so a second profile
would have had to take over from the first.

**Overtemperature, once.** The switch opens from cycle 2000 to cycle 2009: the heat is 0, the zone
falls from 184.82 to 179.94 °C, and in cycle 2010 the controller takes over at 77.02 %, which its
integral built up meanwhile. The bus publishes one event to both subscribers. The second Try-it
publishes in every scan, and the historian counts 10 for one opening. The alarm output now follows
the switch; it used to stay on after the first event for good.

```mermaid
sequenceDiagram
    participant Main
    participant O as Oven (TunnelOvenController)
    participant P as ActiveProfile (IOvenProfile)
    participant Z as Zone (PidController)
    participant B as Bus (OvenEventBus)
    Main->>O: Update(product, zone temperature, overtemperature)
    O->>P: Setpoint, ConveyorSpeed()
    O->>Z: Update(temperature, setpoint)
    Z-->>O: the heat, 0 while the switch is open
    O->>B: Publish(16#A601) when the switch opens
    B->>B: OnOvenEvent for each subscriber
```

## Try it yourself

- Take the classic integral away: in `non-oop/src/Main.st`, change `TN := REAL#30.0` to
  `TN := REAL#0.0` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/tunnel_oven_strategy_observer/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicOvenWarmsUpToTheBreadSetpoint src/Tests.st:34 [2ms]
        reason   : ASSERT_NEAR failed: expected 165.39999389648438, actual 157.4947052001953, delta 0.05000000074505806, diff 7.9052886962890625 (cycle 600, t = T#59900ms)
    FAIL [2/2] TEST_PROGRAM::ClassicOvenCutsTheHeatOnOvertemp src/Tests.st:64 [8ms]
        reason   : ASSERT_NEAR failed: expected 179.94000244140625, actual 153.42922973632813, delta 0.05000000074505806, diff 26.510772705078125 (cycle 2009, t = T#200800ms)
    0 passed, 2 failed, 0 errors (6588ms)
    ```

    With `TN` at 0 `CTRL_PID` has no integral, and the zone stays 27.5 K below its setpoint.
    Change it back afterwards.
- Publish the OOP overtemperature in every scan: in `oop/src/Main.st`, change
  `IF OvertempEdge.Q THEN` to `IF Overtemp THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/tunnel_oven_strategy_observer/oop
    ```

    ```text
    FAIL [3/6] TEST_PROGRAM::OvenCutsTheHeatOnOvertempAndReportsItOnce src/Tests.st:104 [10ms]
        reason   : ASSERT_EQUAL failed: expected 1, actual 10 (cycle 2009, t = T#200800ms)
    5 passed, 1 failed, 0 errors (9047ms)
    ```

    One opening of the switch fills the historian with ten events. Change it back afterwards.
- Add a croissant profile at 200 °C with the conveyor at 30 %, and work out the heat the zone
  needs before you run the test that warms up to it.

## Reference

- Patterns used: [strategy](../../../docs/guides/oop-concepts-in-st.md#strategy) and
  [observer](../../../docs/guides/oop-concepts-in-st.md#observer), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: several zones along the tunnel, a ramp to a new setpoint, the
  conveyor's own drive, and the overtemperature limiter itself, which belongs to the oven's
  safety-rated hardware; the program only cuts its heat command and reports.
- When not to use this: an oven whose supplier delivers the zone controllers, or a single product,
  where the classic block is shorter.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interfaces, the profiles, the subscribers, the bus, the controller and `Main`, and
  `oop/src/Tests.st`, the OOP project; each `Tests.st` holds the simulated zone. The OOP project's
  `io.toml` declares a Modbus TCP device at `127.0.0.1:1508` and an MQTT broker at
  `127.0.0.1:1883`, and its safe state sets the heat and the conveyor's speed to 0 and the alarm output off; its
  `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Oven.ProductId` | `%IW2` | IN |
| `Oven.ZoneTempRaw` | `%IW4` | IN |
| `Oven.OvertempInput` | `%IX0.0` | IN |
| `Oven.HeatCommandRaw` | `%QW2` | OUT |
| `Oven.ConveyorSpeedRaw` | `%QW4` | OUT |
| `Oven.AlarmOut` | `%QX0.0` | OUT |
