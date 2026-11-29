# Refinery Temperature: Three Thermocouples, One Value You Can Trust

A distillation column's overhead temperature is measured by three thermocouples, so that one
failing sensor does not blind the control. Run the classic version, one function block that votes,
checks and smooths, and the OOP version, a chain of decorators that each do one step, and watch a
test in simulated time drift a sensor, throw in a spike, make a real step, lose two sensors and go
out of range. You learn why the median of three beats a mean, why a spike filter must not lock out
for good, and why a bad reading never reaches the output.

## What you learn

- With three good sensors the value is their median, so one drifting sensor cannot pull it; with two
  good, their mean; with fewer the quality is bad and the output holds. This example took the mean
  of the first two good sensors, so a drifting sensor 1 pulled the value along.
- A step of more than 25 K is held for two scans as a spike and accepted on the third as a real
  change. This example held it for good: after any real step the value stayed where it was.
- A bad reading, from a failed vote or a value outside 0 to 400 °C, never reaches the output: the
  smoothing holds on to the last good value. This example passed 0 °C or 400 °C on, and its program
  called every thermocouple good, whatever the card said.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/refinery_temperature_conditioning/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/refinery_temperature_conditioning/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicConditioningVotesHoldsAndAcceptsARealStep (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicTcQualitySeesABrokenThermocouple (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6463ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicTemperatureConditioning` takes the
   median of three good sensors:

    ```st
    IF Good1 AND Good2 AND Good3 THEN
        VotedValue := MAX(MIN(Input1, Input2), MIN(MAX(Input1, Input2), Input3));
    ```

    It marks a value outside 0 to 400 °C bad, holds a step of more than 25 K for two scans with the
    quality uncertain, 1, and smooths the value it tracks with OSCAT's `FT_PT1` over 1 s in every
    scan. The function `TcQuality` turns the card's raw value into a quality: 32767, which many
    analog cards report for a broken thermocouple, is bad.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/refinery_temperature_conditioning/oop
    ```

    ```text
    Running 5 ST test(s) in examples/OSCAT/refinery_temperature_conditioning/oop
    PASS [1/5] TEST_PROGRAM::PipelineVotesHoldsAndAcceptsARealStep (src/Tests.st) [0ms]
    PASS [2/5] TEST_PROGRAM::TcQualitySeesABrokenThermocouple (src/Tests.st) [0ms]
    PASS [3/5] TEST_PROGRAM::DecoratorPipelineClampMarksBadQuality (src/Tests.st) [0ms]
    PASS [4/5] TEST_PROGRAM::DecoratorPipelineLowerClampMarksBadQuality (src/Tests.st) [0ms]
    PASS [5/5] TEST_PROGRAM::DecoratorPipelineParallelInstancesIndependent (src/Tests.st) [0ms]
    5 passed, 0 failed, 0 errors (11934ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. Each step is a decorator implementing `ISignalSource`,
   and `SignalConditioningPipeline.Initialize` wraps them in order:

    ```st
    Voted.SetSources(First := Tc1, Second := Tc2, Third := Tc3);
    Clamped.Wrap(InnerSource := Voted, Minimum := REAL#0.0, Maximum := REAL#400.0);
    SpikeRejected.Wrap(InnerSource := Clamped, MaxStep := REAL#25.0);
    Filtered.Wrap(InnerSource := SpikeRejected, TimeConstant := T#1s);
    ```

    The last decorator smooths with the OSCAT OOP library's `Pt1Filter` the value it tracks, the
    last good one while the value is not good. `Main` builds the pipeline in its first scan.

5. Read `PipelineVotesHoldsAndAcceptsARealStep` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs for 89 cycles, 8.9 s of
   simulated time.

## What happened

**The median.** Sensor 1 has drifted high: 140, 101 and 100 °C, all good. The median is 101 °C, and
the filter's first call gives it. The first Try-it puts back this example's mean of the first two
sensors, and the value is 120.5 °C.

**A spike, then a real step.** In cycle 20 all three read 300 °C for one scan: held as a spike, the
quality uncertain, the output still 101 °C. From cycle 40 they read 200, 161 and 160 °C: held in cycles
40 and 41, accepted on the third scan, cycle 42, when the filter moves a tenth of the way, to
107.0 °C. The second Try-it puts back this example's spike filter, and the step is never accepted.

**Holding on.** Sensors 2 and 3 fail from cycle 60 to cycle 69: the quality is bad and the output
keeps settling towards 161 °C, 161 − 60 × 0.9^19 = 152.9 °C in cycle 60. From cycle 80 all three read
450 °C, above the range: bad again, and the output still settles towards 161 °C, 160.62 °C in cycle
89, instead of jumping to 400 °C.

```mermaid
sequenceDiagram
    participant P as Pipeline (SignalConditioningPipeline)
    participant F as Filtered (Pt1SignalDecorator)
    participant S as SpikeRejected (SpikeRejectDecorator)
    participant C as Clamped (RangeClampDecorator)
    participant V as Voted (VotingDecorator)
    P->>F: Update()
    F->>S: Update()
    S->>C: Update()
    C->>V: Update(), the median of three
    C-->>S: bad outside 0 to 400 °C
    S-->>F: a step held for two scans
    F-->>P: smoothed, or the last good value held
```

## Try it yourself

- Put back this example's vote in the classic block: in `non-oop/src/Main.st`, change
  `VotedValue := MAX(MIN(Input1, Input2), MIN(MAX(Input1, Input2), Input3));` to
  `VotedValue := (Input1 + Input2) / REAL#2.0;` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/refinery_temperature_conditioning/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicConditioningVotesHoldsAndAcceptsARealStep src/Tests.st:41 [0ms]
        reason   : ASSERT_NEAR failed: expected 101, actual 120.5, delta 0.0010000000474974513, diff 19.5 (cycle 1, t = T#0s)
    1 passed, 1 failed, 0 errors (6393ms)
    ```

    The drifting sensor pulls the value 19.5 K high. Change it back afterwards.
- Put back this example's spike filter in the OOP decorator: in `oop/src/Main.st`, change
  `ELSIF HasLastGood AND (ABS(Inner.Value - LastGoodValue) > MaxStepValue) AND SpikeScans < INT#2 THEN`
  to `ELSIF HasLastGood AND (ABS(Inner.Value - LastGoodValue) > MaxStepValue) THEN` and run the OOP
  tests again:

    ```bash
    trust-dev test --project examples/OSCAT/refinery_temperature_conditioning/oop
    ```

    ```text
    FAIL [1/5] TEST_PROGRAM::PipelineVotesHoldsAndAcceptsARealStep src/Tests.st:51 [0ms]
        reason   : ASSERT_EQUAL failed: expected 2, actual 1 (cycle 42, t = T#4100ms)
    4 passed, 1 failed, 0 errors (11866ms)
    ```

    The real step stays a spike, and the value is stuck at 101 °C. Change it back afterwards.
- Add a deviation alarm: when a good sensor is more than 10 K from the median, flag it for
  maintenance, and work out which sensor the test's first phase flags.

## Reference

- Patterns used: [decorator](../../../docs/guides/oop-concepts-in-st.md#decorator), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: a deviation alarm per sensor, the cold-junction compensation and
  linearisation that the input card does, and a time limit on how long a held value may stand in.
- When not to use this: a point with a single sensor, where there is nothing to vote on.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interface, the input, the decorators, the pipeline and `Main`, and `oop/src/Tests.st`, the OOP
  project. The OOP project reads the thermocouples in whole °C. Its `io.toml` declares a Modbus RTU
  device (slave 11 on `loop://thermocouple-dcs`) and an MQTT broker at `127.0.0.1:1883`, and its safe
  state switches the good-quality output off; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Conditioning.Tc1Raw` | `%IW0` | IN |
| `Conditioning.Tc2Raw` | `%IW2` | IN |
| `Conditioning.Tc3Raw` | `%IW4` | IN |
| `Conditioning.ConditionedRaw` | `%QW2` | OUT |
| `Conditioning.GoodQualityOut` | `%QX0.0` | OUT |
