# Ventilation Filter: Smoothing Two Airflows

A ventilation unit measures its intake and exhaust airflow, and both signals jitter with the
turbulence in the ducts, so each is smoothed before the control and the display use it. Run the
classic version, which uses OSCAT's `FT_PT1` twice, and the OOP version, which uses two of the
OSCAT OOP library's `Pt1Filter`, and watch a test in simulated time put a step through both. You
learn what a first-order filter's time constant means in scans, what its gain does, and why two
filters in a row lag more than one.

## What you learn

- A first-order filter moves a part of the way to its input in every scan, the scan time over its
  time constant: with 100 ms and 1 s, a tenth. After one time constant it has covered 65.1 % of a
  step, 1 - 0.9^10.
- The filter's gain multiplies what it settles at: the exhaust transmitter reports half the
  airflow, and its filter's gain of 2 gives the exhaust airflow in m³/s.
- Each filter keeps its own memory, and filters in a row add their lags: the exhaust filter fed
  with the intake's output trails behind both.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/ventilation_filter/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/ventilation_filter/non-oop
    PASS [1/2] TEST_PROGRAM::VentilationFilterClassicKeepsTwoFilterInstancesIndependent (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::VentilationFilterClassicFollowsAStepWithItsTimeConstant (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5241ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. It filters the raw airflow twice:

    ```st
    IntakeFilter(in := RawAirflow, T := T#1s, K := REAL#1.0);
    ExhaustFilter(in := RawAirflow, T := T#1s, K := REAL#2.0);
    ```

    `FT_PT1` returns its input on its first call and then moves by the input times `K`, less its
    output, times the elapsed time over `T`.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/ventilation_filter/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/ventilation_filter/oop
    PASS [1/7] TEST_PROGRAM::VentilationFilterOopKeepTwoInstancesIndependent (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::VentilationFiltersStayIndependentAcrossDifferentSamples (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::VentilationFiltersSurviveBurstOfUpdates (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::VentilationFilterResetClearsOutput (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::VentilationFilterZeroSampleProducesZeroOutput (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::VentilationFilterAcceptsNegativeSample (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::VentilationFiltersFollowAStepWithTheirTimeConstant (src/Tests.st) [0ms]
    7 passed, 0 failed, 0 errors (7135ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It configures both filters in its first scan, with
   `Configure(TimeConstant := T#1s, Gain := ...)`, and updates them in every scan with the raw
   airflow.

5. Read `VentilationFiltersFollowAStepWithTheirTimeConstant` at the end of `oop/src/Tests.st`.
   With `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms
   cycle in simulated time; the raw airflow is 10 m³/s and steps to 12 in cycle 11.

## What happened

**The time constant in scans.** Each filter moves a tenth of the way to its input in every scan,
the first time in cycle 11 itself, when it sees the new value. Ten scans later, one time constant,
in cycle 20, the intake has covered 1 - 0.9^10 = 65.1 % of the 2 m³/s step: 11.30 m³/s. A
continuous filter would have covered 63.2 % after its time constant; the scan's steps make it a
little more. Ten seconds after the step both have settled. The first Try-it gives the intake a
time constant of 3 s, and in cycle 20 it has covered only 29 %, 10.58 m³/s.

**The gain.** The exhaust filter settles at twice its input: 20 m³/s before the step, 24 after it,
22.60 in cycle 20.

**Filters in a row.** The second Try-it feeds the exhaust filter the intake's output instead of
the raw airflow: in cycle 20 it shows 21.21 m³/s where 22.60 was due, as the second filter is
still catching up with the first.

**Blocks or components.** The classic program passes the time constant and the gain in every
call; the OOP program configures each filter once, and its tests show that each keeps its own
output, that `Reset` clears it, and that zero and negative samples pass through.

```mermaid
sequenceDiagram
    participant Main
    participant I as IntakeFilter (Pt1Filter, 1 s, gain 1)
    participant E as ExhaustFilter (Pt1Filter, 1 s, gain 2)
    Main->>I: Update(raw airflow)
    I-->>Main: a tenth of the way to the airflow, every 100 ms
    Main->>E: Update(raw airflow)
    E-->>Main: a tenth of the way to twice the airflow
```

## Try it yourself

- Give the classic test's intake a time constant of 3 s: in `non-oop/src/Tests.st`, change
  `IntakeFilter(in := RawAirflow, T := T#1s, K := REAL#1.0);` to
  `IntakeFilter(in := RawAirflow, T := T#3s, K := REAL#1.0);` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/ventilation_filter/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::VentilationFilterClassicFollowsAStepWithItsTimeConstant src/Tests.st:41 [0ms]
        reason   : ASSERT_NEAR failed: expected 11.300000190734863, actual 10.575057029724121, delta 0.009999999776482582, diff 0.7249431610107422 (cycle 20, t = T#1900ms)
    1 passed, 1 failed, 0 errors (5250ms)
    ```

    A thirtieth of the way per scan: 1 - (29/30)^10 = 29 % after ten scans. Change it back
    afterwards.
- Put the OOP test's filters in a row: in `oop/src/Tests.st`, change
  `ExhaustFilter.Update(Sample := RawAirflow);` to
  `ExhaustFilter.Update(Sample := IntakeFilter.Output);` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/ventilation_filter/oop
    ```

    ```text
    FAIL [7/7] TEST_PROGRAM::VentilationFiltersFollowAStepWithTheirTimeConstant src/Tests.st:148 [0ms]
        reason   : ASSERT_NEAR failed: expected 22.600000381469727, actual 21.210575103759766, delta 0.019999999552965164, diff 1.389425277709961 (cycle 20, t = T#1900ms)
    6 passed, 1 failed, 0 errors (7164ms)
    ```

    The exhaust now lags the intake, which lags the airflow. Change it back afterwards.
- Find the time constant for which the intake covers half the step in ten scans: work out the
  fraction per scan for which 1 minus its complement to the tenth power is 0.5, then test it.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  program holds two filters, each with its own memory.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: real airflow inputs (the program filters a constant), a sensor
  fault check, and the balance between intake and exhaust that the airflows would feed.
- When not to use this: a signal that must react within a scan, such as a trip, which should not
  be filtered at all.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
