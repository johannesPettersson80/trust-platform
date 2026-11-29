# Filter Backwash: One Sequence, Two Media

A water treatment filter is cleaned by a backwash: drain, wash backwards with clean water, rinse
until the water runs clear, back into service. A sand filter washes for 5 minutes and rinses to
2 NTU; a carbon filter washes for 7 and rinses to 1 NTU. Run the classic version, one function
block with the sequence and both media's numbers, and the OOP version, in which a base template
holds the sequence and each medium overrides its numbers, and watch tests in simulated time run
whole backwashes. You learn how a sequence times itself from a start command, why the rinse ends
on a filtered turbidity, and how Template Method keeps one sequence for several media.

## What you learn

- A sequence started by a command keeps its own clock: drain for 60 s, backwash until the medium's
  time, rinse until the water is clear enough, then ready for service. This example used to take
  the elapsed time as an input word that nothing counted.
- The rinse ends on the turbidity smoothed over 5 s, not on one sample: a clear sample amid cloudy
  water must not put a filter back into service.
- Template Method: the base function block runs the steps and asks its own methods for the
  medium's backwash time and rinse limit; sand and carbon override only those.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/filter_backwash_template/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/filter_backwash_template/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicBackwashRunsASandFilterThroughItsSteps (src/Tests.st) [13ms]
    PASS [2/2] TEST_PROGRAM::ClassicBackwashStopsOnALossOfFlow (src/Tests.st) [4ms]
    2 passed, 0 failed, 0 errors (6648ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block starts the clock on the
   rising edge of `StartBackwash`, smooths the turbidity with `FT_PT1` over 5 s, and walks the
   steps:

    ```st
    IF NOT FlowOk THEN
        SequenceStep := INT#90;
        Running := FALSE;
    ELSIF ElapsedSeconds < DINT#60 THEN
        SequenceStep := INT#10;
    ELSIF ElapsedSeconds < RequiredSeconds THEN
        SequenceStep := INT#20;
    ELSIF FilteredTurbidity > TurbidityLimit THEN
        SequenceStep := INT#30;
    ELSE
        SequenceStep := INT#100;
        Running := FALSE;
    END_IF;
    ```

    Step 10 drains, 20 backwashes (the backwash valve is open), 30 rinses (the rinse valve is
    open), 100 is ready for service, and 90 is a fault: a loss of flow stops the sequence until the
    next start.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/filter_backwash_template/oop
    ```

    ```text
    Running 9 ST test(s) in examples/OSCAT/filter_backwash_template/oop
    PASS [1/9] TEST_PROGRAM::BackwashTemplateUsesMediaSpecificHooks (src/Tests.st) [0ms]
    PASS [2/9] TEST_PROGRAM::BackwashTemplateRunsRepeatedlyOnSameInstance (src/Tests.st) [0ms]
    PASS [3/9] TEST_PROGRAM::BackwashStepBoundariesAreExact (src/Tests.st) [0ms]
    PASS [4/9] TEST_PROGRAM::BackwashFlowLossOverridesAllOtherSteps (src/Tests.st) [0ms]
    PASS [5/9] TEST_PROGRAM::BackwashSandAndCarbonAreIsolated (src/Tests.st) [0ms]
    PASS [6/9] TEST_PROGRAM::BackwashControllerRunsASandFilterThroughItsSteps (src/Tests.st) [16ms]
    PASS [7/9] TEST_PROGRAM::BackwashControllerRunsACarbonFilterLonger (src/Tests.st) [22ms]
    PASS [8/9] TEST_PROGRAM::BackwashControllerStopsOnALossOfFlow (src/Tests.st) [5ms]
    PASS [9/9] TEST_PROGRAM::BackwashCarbonRinseLimitIsStricter (src/Tests.st) [0ms]
    9 passed, 0 failed, 0 errors (7478ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `BaseBackwashTemplate.RunTemplate` holds the same steps
   and asks `RequiredBackwashSeconds()` and `RinseTurbidityLimit()`; `SandFilterBackwash` and
   `CarbonFilterBackwash` override them. `BackwashController` keeps the clock, filters the turbidity
   with the OSCAT OOP library's `Pt1Filter` and gives the template both:

    ```st
    IF FilterType = INT#2 THEN
        LastResultValue := Carbon.RunTemplate(ElapsedSeconds := ElapsedSeconds, TurbidityNtu := FilteredValue, FlowOk := FlowOk);
    ELSE
        LastResultValue := Sand.RunTemplate(ElapsedSeconds := ElapsedSeconds, TurbidityNtu := FilteredValue, FlowOk := FlowOk);
    END_IF;
    ```

    A step of 100 or 90 ends the run and holds until the next start. `Main` sets the controller up
    in its first scan and passes it the start command, the flow switch and the turbidity.

5. Read `BackwashControllerRunsASandFilterThroughItsSteps` in `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs a whole backwash in
   simulated time, 3,381 cycles: the start in cycle 2, cloudy water at 6 NTU until 330 s of the
   sequence, then clear water at 1 NTU.

## What happened

**The sequence keeps its own clock.** The filter drains until 60 s (step 10 in cycle 300),
backwashes until 300 s (step 20 in cycle 1000) and rinses (step 30 in cycle 3100). The program
used to take the elapsed time from an input word, so it ran only as fast as something outside
counted, and its flow input was fixed at TRUE.

**The rinse ends on clear water, smoothed.** The water clears in cycle 3302, and the filter moves
2 % of the way to 1 NTU per scan, 0.1 s over 5 s: 1 + 5 × 0.98^79 = 2.01 NTU in cycle 3380, still
rinsing, and 1 + 5 × 0.98^80 = 1.99 in cycle 3381, ready for service. The first Try-it ends the
rinse on the raw value, and the filter is ready 8 s early. The OOP version used to decide on the
raw value too, and filter the turbidity only for show.

**Two media, one sequence.** A carbon filter is still backwashing at 360 s, where sand rinses, and
rinses to 1 NTU: with clear water at 0.4 NTU from 450 s it is ready in cycle 4612, when
0.4 + 5.6 × 0.98^111 = 0.995 NTU. The second Try-it runs it on sand's template, and it rinses at
360 s. A third medium is one more template with two overrides, and `RunTemplate` does not change.

**A loss of flow.** Without flow there is no backwash: the sequence stops in step 90 with both
valves shut, holds there when the flow comes back, and starts again with the drain on the next
start.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Drain: start
    Drain --> Backwash: 60 s
    Backwash --> Rinse: medium's time
    Rinse --> Ready: filtered turbidity below the limit
    Drain --> Fault: no flow
    Backwash --> Fault: no flow
    Rinse --> Fault: no flow
    Ready --> Drain: start
    Fault --> Drain: start
```

## Try it yourself

- End the classic rinse on the raw turbidity: in `non-oop/src/Main.st`, change
  `ELSIF FilteredTurbidity > TurbidityLimit THEN` to `ELSIF TurbidityNtu > TurbidityLimit THEN`
  and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/filter_backwash_template/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicBackwashRunsASandFilterThroughItsSteps src/Tests.st:35 [13ms]
        reason   : ASSERT_EQUAL failed: expected 30, actual 100 (cycle 3380, t = T#337900ms)
    1 passed, 1 failed, 0 errors (6396ms)
    ```

    The first clear sample puts the filter back into service. Change it back afterwards.
- Run the OOP test's carbon filter on sand's template: in `oop/src/Tests.st`, change
  `Backwash.Update(FilterType := INT#2, StartBackwash := Cycle = 2, TurbidityNtu := Turbidity, FlowOk := TRUE);`
  to
  `Backwash.Update(FilterType := INT#1, StartBackwash := Cycle = 2, TurbidityNtu := Turbidity, FlowOk := TRUE);`
  and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/filter_backwash_template/oop
    ```

    ```text
    FAIL [7/9] TEST_PROGRAM::BackwashControllerRunsACarbonFilterLonger src/Tests.st:181 [17ms]
        reason   : ASSERT_EQUAL failed: expected 20, actual 30 (cycle 3602, t = T#360100ms)
    8 passed, 1 failed, 0 errors (7572ms)
    ```

    The carbon filter stops washing two minutes early. Change it back afterwards.
- Add an anthracite filter that washes for 6 minutes and rinses to 1.5 NTU: a third template with
  two overrides, and work out in which cycle its backwash ends.

## Reference

- Patterns used: [template method](../../../docs/guides/oop-concepts-in-st.md#template-method),
  with [inheritance](../../../docs/guides/oop-concepts-in-st.md#inheritance) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: the pumps and the air scour of a real backwash, a minimum time
  between backwashes, a start that waits for the filter to be taken out of service, and an alarm
  when the rinse never clears.
- When not to use this: a filter whose backwash its supplier's controller runs, or a single
  medium, where the classic block is shorter.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the result record, the templates, the controller and `Main`, and `oop/src/Tests.st`, the OOP
  project. The OOP project's `io.toml` declares a Modbus RTU device (slave 121 on
  `loop://filter-flow-pressure`) and an MQTT broker at `127.0.0.1:1883`, and shuts both valves in
  its safe state; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Backwash.StartBackwash` | `%IX0.0` | IN |
| `Backwash.FlowOk` | `%IX0.1` | IN |
| `Backwash.FilterType` | `%IW2` | IN |
| `Backwash.TurbidityRaw` | `%IW4` | IN |
| `Backwash.BackwashValveOut` | `%QX0.0` | OUT |
| `Backwash.RinseValveOut` | `%QX0.1` | OUT |
