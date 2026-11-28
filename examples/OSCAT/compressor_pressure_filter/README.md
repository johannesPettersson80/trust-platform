# Compressor Pressure Filter: A First-Order Filter Before an Alarm

A piston compressor's discharge pressure pulses with every stroke, so the high-pressure alarm must
see a smoothed value or it would chatter on every pulse. Run the classic version, which chains
OSCAT's `FT_PT1` into `HYST`, and the OOP version, which chains the OSCAT OOP library's `Pt1Filter`
into `HysteresisSwitch`, and watch a test in simulated time feed both a pulsing pressure. You learn
what a first-order filter does to a signal, and how its time constant decides what reaches an
alarm.

## What you learn

- A first-order filter moves its output part of the way to each new reading, the elapsed time
  divided by its time constant: with 1 s and a reading every 100 ms, a tenth of the way.
- Pulses much faster than the time constant pass only as their average and a small ripple, so the
  alarm sees 9 bar where every second raw reading is 11 bar.
- The alarm's hysteresis band, on above 10 bar and off below 4 bar, decides when it clears; a low
  limit far below the normal pressure keeps the alarm on until the pressure is relieved.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/compressor_pressure_filter/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/compressor_pressure_filter/non-oop
    PASS [1/2] TEST_PROGRAM::CompressorPressureFilterClassicFiltersBeforeAlarm (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::CompressorPressureFilterClassicKeepsThePulsesFromTheAlarm (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5342ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. It filters the raw pressure with a time
   constant of 1 s and gives the filtered value to the alarm:

    ```st
    PressureFilter(in := RawPressureBar, T := T#1s, K := REAL#1.0);
    FilteredPressureBar := PressureFilter.out;
    PressureAlarm(In := FilteredPressureBar, HIGH_LIMIT := REAL#10.0, LOW_LIMIT := REAL#4.0);
    AlarmActive := PressureAlarm.Q;
    ```

    `FT_PT1` returns the reading itself on its first call; after that it moves by the difference
    times the elapsed time over `T`.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/compressor_pressure_filter/oop
    ```

    ```text
    Running 6 ST test(s) in examples/OSCAT/compressor_pressure_filter/oop
    PASS [1/6] TEST_PROGRAM::CompressorPressureFilterOopFilterBeforeAlarm (src/Tests.st) [0ms]
    PASS [2/6] TEST_PROGRAM::CompressorAlarmTracksMultiplePressureReadings (src/Tests.st) [0ms]
    PASS [3/6] TEST_PROGRAM::CompressorAlarmHoldsThroughDeadband (src/Tests.st) [0ms]
    PASS [4/6] TEST_PROGRAM::CompressorTwoTagsAreIsolated (src/Tests.st) [0ms]
    PASS [5/6] TEST_PROGRAM::CompressorFilterKeepsThePistonPulsesFromTheAlarm (src/Tests.st) [0ms]
    PASS [6/6] TEST_PROGRAM::CompressorInvertedLimitsRaiseError (src/Tests.st) [0ms]
    6 passed, 0 failed, 0 errors (7796ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It makes the whole call sequence in every scan:

    ```st
    PressureFilter.Initialize();
    PressureFilter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
    FilteredPressureBar := PressureFilter.Update(Sample := RawPressureBar);
    AlarmLimits.Low := REAL#4.0;
    AlarmLimits.High := REAL#10.0;
    PressureAlarm.Initialize();
    PressureAlarm.SetLimits(Limits := AlarmLimits);
    AlarmActive := PressureAlarm.Update(MeasuredValue := FilteredPressureBar);
    ```

    `Initialize`, `Configure` and `SetLimits` keep the filter's output and the switch's state, so
    calling them in every scan does no harm.

5. Read `CompressorFilterKeepsThePistonPulsesFromTheAlarm` in `oop/src/Tests.st`. Its attribute
   `{attribute 'test_cycle' := 'T#100ms'}` and its call of `TEST_FINISHED()` make it run once per
   100 ms cycle in simulated time; the raw pressure is 7 bar and 11 bar in turn, and the alarm must
   stay off in every one of its 100 cycles.

## What happened

**The filter passes the average.** With a time constant of 1 s and a reading every 100 ms, the
filter moves a tenth of the way to each reading. After an 11 bar reading it stands at
0.9 times its value before plus 1.1, and after a 7 bar reading at 0.9 times its value before plus
0.7; the two settle at 9.1 bar and 8.9 bar. The alarm at 10 bar never sees more than 9.1 bar, while
every second raw reading is 11 bar, as both Try-its show.

**The band decides the clear.** The alarm goes on above 10 bar and off below 4 bar, and between the
two it keeps its state, as `CompressorAlarmHoldsThroughDeadband` shows: on at 12 bar, still on at
8 and 5 bar, off at 3 bar, still off at 7 bar. A compressor that runs at 7 bar keeps the alarm on
after a high-pressure event until its pressure is relieved below 4 bar; a band from 9 to 10 bar
would clear it on the way back to normal.

**Blocks or components.** The classic program calls `FT_PT1` and `HYST` with all their inputs. The
OOP components take their configuration through methods and check it:
`CompressorInvertedLimitsRaiseError` gives a high limit below the low one and gets `Error`. A
second pressure tap is a second instance of each, as `CompressorTwoTagsAreIsolated` shows.

```mermaid
sequenceDiagram
    participant Main
    participant F as PressureFilter (Pt1Filter)
    participant A as PressureAlarm (HysteresisSwitch)
    Main->>F: Update(raw pressure)
    F-->>Main: a tenth of the way to the reading, every 100 ms at 1 s
    Main->>A: Update(filtered pressure)
    A-->>Main: on above 10 bar, off below 4 bar
```

## Try it yourself

- Shorten the classic test's filter to one cycle: in `non-oop/src/Tests.st`, change
  `PulseFilter(in := Raw, T := T#1s` to `PulseFilter(in := Raw, T := T#100ms` and run the classic
  tests again:

    ```bash
    trust-dev test --project examples/OSCAT/compressor_pressure_filter/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::CompressorPressureFilterClassicKeepsThePulsesFromTheAlarm src/Tests.st:34 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 2, t = T#100ms)
    1 passed, 1 failed, 0 errors (5345ms)
    ```

    With a time constant equal to the cycle the filter moves all the way to each reading, and the
    first 11 bar reading, at 100 ms, raises the alarm. Change it back afterwards.
- Give the OOP test's alarm the raw pressure: in `oop/src/Tests.st`, change
  `PressureAlarm.Update(MeasuredValue := Filtered)` to `PressureAlarm.Update(MeasuredValue := Raw)`
  and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/compressor_pressure_filter/oop
    ```

    ```text
    FAIL [5/6] TEST_PROGRAM::CompressorFilterKeepsThePistonPulsesFromTheAlarm src/Tests.st:135 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 2, t = T#100ms)
    5 passed, 1 failed, 0 errors (7828ms)
    ```

    The first pulse to 11 bar raises the alarm. Change it back afterwards.
- Move the low limit to 9 bar and give the test a pressure that rises to 12 bar and returns to
  7 bar: the alarm now clears on the way back.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: a pressure that changes in the program (it reads a constant
  11 bar), a high-pressure trip that stops the compressor, and a delay or acknowledgement of the
  alarm.
- When not to use this: one pressure tap with constant limits, where the classic program is
  shorter; the components earn their cost when a second tag needs the same filter and band.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
