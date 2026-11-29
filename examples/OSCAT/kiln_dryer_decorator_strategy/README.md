# Kiln Dryer: A Measuring Chain and a Profile per Product

A lumber kiln heats according to the wood's moisture, and softwood and hardwood dry by different
profiles. Run the classic version, one function block around OSCAT's `FT_PT1`, and the OOP
version, in which decorators build the moisture measuring chain and a strategy per product
works out the heat, and watch a test in simulated time put a step and a bad reading through the
chain. You learn how a chain of decorators checks and smooths a measurement, why a bad reading
must not reach the heater, and how a strategy swaps the profile without an `IF` in the controller.

## What you learn

- The moisture reading passes a chain: a range check marks a reading outside 0 to 100 % bad, and
  a filter smooths the good ones over 1 s. A bad reading keeps the last good value: this example
  used to pass it on, and one glitch put the heat at 100 %.
- The filter moves a tenth of the way to a new reading per 100 ms scan: after a step from 20 % to
  30 % it reads 26.51 % ten scans later.
- Each product's profile is a strategy behind one interface: softwood heats 3 % per % of moisture
  above 12 %, hardwood 2 % per % above 8 %, up to 80 %.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/kiln_dryer_decorator_strategy/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/kiln_dryer_decorator_strategy/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicKilnDryerFiltersAndHoldsABadReading (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicKilnDryerSwitchesProfileWithTheProduct (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6492ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicKilnDryer` checks the reading and
   filters only a good one:

    ```st
    IF RawMoisturePct < REAL#0.0 OR RawMoisturePct > REAL#100.0 THEN
        MoistureQuality := BYTE#0;
    ELSE
        MoistureQuality := BYTE#2;
        MoistureFilter(in := RawMoisturePct, T := T#1s, K := REAL#1.0);
        Moisture := MoistureFilter.out;
    END_IF;
    ```

    A bad reading leaves `Moisture` as it was. Then the product picks the profile's numbers in an
    `IF`.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/kiln_dryer_decorator_strategy/oop
    ```

    ```text
    Running 5 ST test(s) in examples/OSCAT/kiln_dryer_decorator_strategy/oop
    PASS [1/5] TEST_PROGRAM::KilnDryerFiltersAndHoldsABadReading (src/Tests.st) [0ms]
    PASS [2/5] TEST_PROGRAM::KilnDryerSwitchesProfileWithTheProduct (src/Tests.st) [0ms]
    PASS [3/5] TEST_PROGRAM::KilnDecoratorAndStrategyReevaluateAcrossScans (src/Tests.st) [0ms]
    PASS [4/5] TEST_PROGRAM::KilnStrategiesRespectTargetAndCeilings (src/Tests.st) [0ms]
    PASS [5/5] TEST_PROGRAM::KilnDecoratorChainsAreIndependent (src/Tests.st) [0ms]
    5 passed, 0 failed, 0 errors (9041ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `RawMoistureInput`, `MoistureClampDecorator` and
   `MoistureFilterDecorator` all implement `IMoistureSource`, and each decorator wraps the one
   before it. `KilnDryerController.Initialize` builds the chain:

    ```st
    Clamped.Wrap(Source := Raw);
    Filtered.Wrap(Source := Clamped);
    Moisture := Filtered;
    ```

    The controller reads only `Moisture`, the end of the chain. The filter decorator smooths a good
    reading with the OSCAT OOP library's `Pt1Filter` and keeps its last value while the reading is
    bad. `SoftwoodStrategy` and `HardwoodStrategy` implement `IDryingStrategy`, and the product
    selects which one `ActiveStrategy` refers to. `Main` builds the chain in its first scan.

5. Read `KilnDryerFiltersAndHoldsABadReading` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time: softwood at 20 % moisture, 30 % from cycle 11, and one bad reading of 150 % in
   cycle 60.

## What happened

**The filter.** The filter gives 20 % on its first call, so the heat is (20 − 12) × 3 = 24 %. From
the step it moves a tenth of the way per scan: 30 − 10 × 0.9^10 = 26.51 % in cycle 20, heat
43.54 %. The second Try-it ends the chain at the clamp, which leaves the filter out, and the
moisture is already at 30 % in cycle 20.

**A bad reading.** In cycle 59 the filter reads 30 − 10 × 0.9^49 = 29.94 %, heat 53.83 %. The
reading of 150 % in cycle 60 is outside the range: the quality is 0, the moisture keeps its value
and the heat stays at 53.83 %; in cycle 61 the reading is good again. This example's filter
decorator used to pass a bad reading on unfiltered, the clamped 100 %, and the heat went to
100 %; its classic version had no filter at all. The first Try-it lets every reading through, and
the glitch pulls the filtered moisture up enough to set the heat to 89.85 %.

**Strategies.** At 30 % moisture hardwood heats (30 − 8) × 2 = 44 % with the fans at 30 %, and
softwood (30 − 12) × 3 = 54 % with the fans at 45 %. The classic block chooses the numbers in an
`IF`; the OOP controller calls whichever strategy `ActiveStrategy` refers to, so a third wood is a
third strategy and the controller does not change.

```mermaid
sequenceDiagram
    participant C as Dryer (KilnDryerController)
    participant F as Filtered (MoistureFilterDecorator)
    participant K as Clamped (MoistureClampDecorator)
    participant R as Raw (RawMoistureInput)
    participant S as ActiveStrategy (IDryingStrategy)
    C->>F: Update()
    F->>K: Update()
    K->>R: Update()
    K-->>F: value, quality 0 outside 0 to 100 %
    F-->>C: filtered value, or the last good one
    C->>S: HeatCommand(moisture), FanSpeed(moisture)
```

## Try it yourself

- Let every classic reading through: in `non-oop/src/Main.st`, change
  `IF RawMoisturePct < REAL#0.0 OR RawMoisturePct > REAL#100.0 THEN` to `IF FALSE THEN` and run
  the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/kiln_dryer_decorator_strategy/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicKilnDryerFiltersAndHoldsABadReading src/Tests.st:31 [0ms]
        reason   : ASSERT_NEAR failed: expected 53.83000183105469, actual 89.84539031982422, delta 0.019999999552965164, diff 36.01538848876953 (cycle 60, t = T#5900ms)
    1 passed, 1 failed, 0 errors (6284ms)
    ```

    One glitch of 150 % moves the heat from 54 to 90 %. Change it back afterwards.
- End the OOP chain at the clamp: in `oop/src/Main.st`, change `Moisture := Filtered;` to
  `Moisture := Clamped;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/kiln_dryer_decorator_strategy/oop
    ```

    ```text
    FAIL [1/5] TEST_PROGRAM::KilnDryerFiltersAndHoldsABadReading src/Tests.st:32 [0ms]
        reason   : ASSERT_NEAR failed: expected 26.510000228881836, actual 30, delta 0.009999999776482582, diff 3.489999771118164 (cycle 20, t = T#1900ms)
    4 passed, 1 failed, 0 errors (9041ms)
    ```

    Without the filter decorator the moisture jumps with every reading. Change it back afterwards.
- Add a decorator that converts a probe's resistance to moisture before the clamp, and put it in
  the chain without changing the controller.

## Reference

- Patterns used: [decorator](../../../docs/guides/oop-concepts-in-st.md#decorator) and
  [strategy](../../../docs/guides/oop-concepts-in-st.md#strategy), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: a real drying schedule, which sets the kiln's temperature and
  humidity by moisture stage over days; an alarm when the reading stays bad; the moisture of
  several probes; and the kiln's temperature control itself.
- When not to use this: a kiln whose supplier delivers the drying controller, or a single product
  with one probe, where the classic block is shorter.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interfaces, the source, the decorators, the strategies, the controller and `Main`, and
  `oop/src/Tests.st`, the OOP project. The OOP project's `io.toml` declares a Modbus TCP device at
  `127.0.0.1:1513` and an MQTT broker at `127.0.0.1:1883`, and its safe state sets the heat and the fan to 0;
  its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Dryer.ProductId` | `%IW0` | IN |
| `Dryer.MoistureRaw` | `%IW2` | IN |
| `Dryer.HeatCommandRaw` | `%QW0` | OUT |
| `Dryer.FanSpeedRaw` | `%QW2` | OUT |
