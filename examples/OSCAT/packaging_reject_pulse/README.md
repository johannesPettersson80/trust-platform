# Packaging Reject Pulse: One Stroke per Defect

On a packaging line, a camera flags defective packages, and a reject solenoid pushes each one off
the belt as it passes. Run the classic version, a reject station built on OSCAT's `TP_X` and
`COUNT_DR`, and the OOP version, which counts with the OSCAT OOP library's `DwordCounter`, and
watch tests in simulated time, 10 ms a cycle, follow the solenoid through defects short, long and
close together. You learn why a reject is an edge-triggered pulse, what a retriggerable pulse does
for packages close together, and why the task must be fast for a short pulse.

## What you learn

- A reject fires once per defect, on the rising edge of the defect signal, for a fixed time: the
  solenoid must neither follow the signal nor strike again while a long defect lasts.
- `TP_X` is a retriggerable pulse: a defect that comes while a stroke runs starts the stroke again,
  so two packages close together get one long stroke, and both are counted.
- A 150 ms stroke needs a task well below it: at 10 ms the stroke is right to 10 ms, where a 50 ms
  task would make it last 150 to 200 ms.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/packaging_reject_pulse/non-oop
    ```

    ```text
    Running 1 ST test(s) in examples/OSCAT/packaging_reject_pulse/non-oop
    PASS [1/1] TEST_PROGRAM::PackagingRejectClassicFiresOncePerDefect (src/Tests.st) [0ms]
    1 passed, 0 failed, 0 errors (5261ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block `ClassicRejectStation`
   gives the defect signal to the pulse and to the counter in every scan:

    ```st
    RejectPulse(IN := DefectDetected, PT := RejectTime);
    RejectSolenoid := RejectPulse.Q;
    Rejects(SetIn := FALSE, IN := DWORD#0, UP := DefectDetected, DN := FALSE, StepSize := DWORD#1, MX := DWORD#16#FFFFFFFF, RST := FALSE);
    RejectCount := Rejects.CNT;
    ```

    `TP_X` sets `Q` on a rising edge of `IN` and clears it `PT` later; `COUNT_DR` counts the rising
    edges of `UP`. The task runs every 10 ms (`Configuration.st`).

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/packaging_reject_pulse/oop
    ```

    ```text
    Running 5 ST test(s) in examples/OSCAT/packaging_reject_pulse/oop
    PASS [1/5] TEST_PROGRAM::PackagingRejectStationStaysOffWithoutDefect (src/Tests.st) [0ms]
    PASS [2/5] TEST_PROGRAM::PackagingRejectStationFiresOncePerDefect (src/Tests.st) [0ms]
    PASS [3/5] TEST_PROGRAM::PackagingRejectStationRestartsForADefectDuringThePulse (src/Tests.st) [0ms]
    PASS [4/5] TEST_PROGRAM::PackagingRejectStationTakesItsConfiguredTime (src/Tests.st) [0ms]
    PASS [5/5] TEST_PROGRAM::PackagingRejectStationTwoStationsAreIndependent (src/Tests.st) [0ms]
    5 passed, 0 failed, 0 errors (7156ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `RejectStation` takes its stroke time through
   `Configure` and the defect signal through `Update`:

    ```st
    RejectPulse(IN := DefectDetected, PT := RejectTimeValue);
    Rejects.Update(Up := DefectDetected, Down := FALSE);
    Update := RejectPulse.Q;
    ```

    `Main` sets the station up in its first scan, with a stroke of 150 ms, and passes the defect
    signal in every scan. The OSCAT OOP library has no pulse component, so the station holds the
    classic `TP_X` itself.

5. Read `PackagingRejectStationFiresOncePerDefect` in `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#10ms'}` and `TEST_FINISHED()` it runs once per 10 ms cycle in
   simulated time: a defect in cycles 3 and 4, one in cycle 30, and a long one from cycle 60 to
   100.

## What happened

**One stroke per defect.** The defect seen in cycles 3 and 4 fires the solenoid from cycle 3 to
cycle 17 and it is off in cycle 18: 15 cycles, 150 ms. The one in cycle 30 fires it again. The long
defect from cycle 60 fires it once, and it is off in cycle 80 while the defect is still seen. Three
rejects are counted. The first Try-it lets the solenoid follow the defect signal, and it is off in
cycle 17, after a stroke of 20 ms.

**Packages close together.** In `PackagingRejectStationRestartsForADefectDuringThePulse` a second
defect comes in cycle 10, 70 ms into the first stroke. `TP_X` starts the stroke again, so the
solenoid stays on until cycle 24 and goes off in cycle 25, 150 ms after the second defect, and both
packages are counted. The second Try-it counts strokes instead of defects, and the two packages
count as one reject.

**Why not a pulse generator.** This example used to drive the solenoid with OSCAT's `GEN_PULSE`
while a defect was seen. A generator starts low, so its first stroke came one low time, 500 ms,
after the defect, by when the package had passed, and it struck again every 650 ms for as long as
the defect lasted. A reject is a pulse timer's job; the example `conveyor_pulse` shows the
generator where it belongs.

**Blocks or components.** The classic station wires `TP_X` and `COUNT_DR` with all their inputs;
the OOP station takes its time through `Configure`, counts with `DwordCounter`, and a second
station is a second instance, as `PackagingRejectStationTwoStationsAreIndependent` shows.

```mermaid
sequenceDiagram
    participant Main
    participant S as Station (RejectStation)
    participant P as RejectPulse (TP_X)
    participant C as Rejects (DwordCounter)
    Main->>S: Update(DefectDetected), every 10 ms
    S->>P: IN := DefectDetected, PT := 150 ms
    P-->>S: Q from each rising edge for 150 ms
    S->>C: Update(Up := DefectDetected)
    S-->>Main: the solenoid; RejectCount
```

## Try it yourself

- Let the classic solenoid follow the defect signal: in `non-oop/src/Main.st`, change
  `RejectSolenoid := RejectPulse.Q;` to `RejectSolenoid := DefectDetected;` and run the classic
  tests again:

    ```bash
    trust-dev test --project examples/OSCAT/packaging_reject_pulse/non-oop
    ```

    ```text
    FAIL [1/1] TEST_PROGRAM::PackagingRejectClassicFiresOncePerDefect src/Tests.st:19 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 17, t = T#160ms)
    0 passed, 1 failed, 0 errors (5241ms)
    ```

    The defect was seen for 20 ms, too short a stroke to push a package off. Change it back
    afterwards.
- Count strokes instead of defects: in `oop/src/Main.st`, change
  `Rejects.Update(Up := DefectDetected, Down := FALSE);` to
  `Rejects.Update(Up := RejectPulse.Q, Down := FALSE);` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/packaging_reject_pulse/oop
    ```

    ```text
    FAIL [3/5] TEST_PROGRAM::PackagingRejectStationRestartsForADefectDuringThePulse src/Tests.st:65 [0ms]
        reason   : ASSERT_EQUAL failed: expected 2, actual 1 (cycle 25, t = T#240ms)
    4 passed, 1 failed, 0 errors (6989ms)
    ```

    Two packages went off in one stroke, and the count shows one. Change it back afterwards.
- The camera sits 1.2 m before the solenoid on a belt running at 0.5 m/s: delay each defect by the
  2.4 s the package takes to reach the solenoid, and work out in which cycle the stroke starts for
  a defect seen in cycle 3.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  station holds a pulse and a counter.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: the delay from the camera to the solenoid, which the third Try-it
  asks for; a check that the package really left the belt; and a stop when too many rejects come
  in a row.
- When not to use this: a reject driven by a shift register that tracks each package along the
  belt, or a reject that a smart camera times itself.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the station and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or
  outputs; both run their task every 10 ms.
