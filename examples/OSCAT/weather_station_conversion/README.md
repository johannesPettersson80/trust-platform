# Weather Station Conversion: Beaufort Force and Compass Points

A weather station's anemometer gives the wind speed in m/s and its vane the heading in degrees,
and the display wants the Beaufort force and a compass point. Run the classic version, which calls
OSCAT's `MS_TO_BFT` and `DEG_TO_DIR`, and the OOP version, which uses the OSCAT OOP library's
`UnitConverter` and `AutomationContext`, and check them against values worked out by hand. You
learn how the Beaufort force follows from the wind speed, how a heading becomes one of four,
eight or sixteen compass points, and why a test must not compare a function with itself.

## What you learn

- The Beaufort force is the empirical formula (v / 0.836)^(2/3), rounded: 10 m/s gives 5.23,
  force 5, a fresh breeze; the rounding puts the edges of the forces where the Beaufort table has
  them, 8.0 m/s for force 5.
- `DEG_TO_DIR`'s `N` counts "digits": 1 gives N, E, S and W, 2 eight points, 3 sixteen, each
  covering 360° divided by their number around its direction.
- A test of a conversion needs numbers worked out apart from the code: comparing a function with
  itself, as this example's test used to, passes whatever the function gives.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/weather_station_conversion/non-oop
    ```

    ```text
    Running 1 ST test(s) in examples/OSCAT/weather_station_conversion/non-oop
    PASS [1/1] TEST_PROGRAM::WeatherStationConversionClassicConvertsWindData (src/Tests.st) [0ms]
    1 passed, 0 failed, 0 errors (4971ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. It loads OSCAT's constants, which hold the
   compass names, and converts:

    ```st
    BeaufortIndex := MS_TO_BFT(MS := WindMetersPerSecond);
    WindDirection := DEG_TO_DIR(DEG := WindDegrees, N := INT#3, L := INT#1);
    ```

    `MS_TO_BFT` computes `(MS * 1.196172)^0.666667` and rounds it; `DEG_TO_DIR` with three digits
    picks one of sixteen names in English (`L := 1`).

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/weather_station_conversion/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/weather_station_conversion/oop
    PASS [1/8] TEST_PROGRAM::WeatherStationConversionOopConvertWindData (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::WeatherStationConvertsMultipleWindReadingsOnSameInstance (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::WeatherStationConverterReturnsStableValuesOnRepeatedInput (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::WeatherStationConverterTemperatureRoundTrips (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::WeatherStationContextInitializeLoadsConstants (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::WeatherStationConverterHandlesEdgeWindSpeeds (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::WeatherStationConverterKmhRoundTrips (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::WeatherStationComponentsGiveWorkedValues (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (7882ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It sets the context and the converter up in its first
   scan, then converts in every scan with `Converter.BeaufortFromMetersPerSecond` and
   `Context.DirectionName`, which names sixteen points.

5. Read `WeatherStationConversionClassicConvertsWindData` in `non-oop/src/Tests.st`: each
   assertion's expected value is worked out in the comment above it.

## What happened

**The Beaufort force.** 0.2 m/s gives 0.39 and rounds to force 0, calm; 10 m/s gives 5.23, force 5;
32.7 m/s gives 11.52, force 12, a hurricane. On the OOP side, 7 m/s gives 4.12, force 4, and
25 m/s gives 9.63, force 10. The second Try-it raises 7 to 8 m/s, where the formula gives 4.51 and
rounds up: 8.0 m/s is where the table's force 5 begins.

**Compass points.** With sixteen points of 22.5° each, 90° is E, 225° is SW, 292° is WNW, and 350°
is within 11.25° of north and rounds to N. With four points, 100° is E. The first Try-it asks for
225° with four points, and it becomes W: with four points, a heading halfway between two of them
goes to the next one round.

**Testing a conversion.** The classic test used to assert that `MS_TO_BFT(10)` equals
`MS_TO_BFT(10)`, which passes for any formula. It now checks values worked out from the formula
and the compass, so a wrong factor or a wrong number of points fails it.

**Blocks or components.** The classic program calls the functions directly. The OOP converter and
context wrap them in named methods; the context loads OSCAT's constants when it is first asked, and
returns an empty name if it cannot.

```mermaid
sequenceDiagram
    participant Main
    participant U as Converter (UnitConverter)
    participant X as Context (AutomationContext)
    Main->>U: BeaufortFromMetersPerSecond(10 m/s)
    U-->>Main: 5, a fresh breeze
    Main->>X: DirectionName(90 degrees)
    X-->>Main: E, one of sixteen points
```

## Try it yourself

- Ask for four compass points: in `non-oop/src/Tests.st`, change
  `DEG_TO_DIR(DEG := INT#225, N := INT#3, L := INT#1)` to
  `DEG_TO_DIR(DEG := INT#225, N := INT#1, L := INT#1)` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/weather_station_conversion/non-oop
    ```

    ```text
    FAIL [1/1] TEST_PROGRAM::WeatherStationConversionClassicConvertsWindData src/Tests.st:19 [0ms]
        reason   : ASSERT_EQUAL failed: expected 'SW', actual 'W'
    0 passed, 1 failed, 0 errors (4818ms)
    ```

    South-west is not one of four points. Change it back afterwards.
- Raise the OOP test's moderate breeze to 8 m/s: in `oop/src/Tests.st`, change
  `Converter.BeaufortFromMetersPerSecond(Mps := REAL#7.0)` to
  `Converter.BeaufortFromMetersPerSecond(Mps := REAL#8.0)` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/weather_station_conversion/oop
    ```

    ```text
    FAIL [8/8] TEST_PROGRAM::WeatherStationComponentsGiveWorkedValues src/Tests.st:144 [0ms]
        reason   : ASSERT_EQUAL failed: expected 4, actual 5
    7 passed, 1 failed, 0 errors (8057ms)
    ```

    8 m/s is a fresh breeze, force 5. Change it back afterwards.
- Find the wind speed where force 8, a gale, begins: solve (v / 0.836)^(2/3) = 7.5 for v, then
  check it with `MS_TO_BFT` just below and above.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  program holds a converter and a context.
- What the example leaves out: real anemometer and vane inputs (the programs convert constants),
  gusts and averaging over ten minutes, as weather services report the wind, and a vane's offset
  from north.
- When not to use this: a display that shows the wind in m/s only, where no conversion is needed.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
