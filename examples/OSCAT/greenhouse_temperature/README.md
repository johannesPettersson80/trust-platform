# Greenhouse Temperature: Conversion and a Switching Band

A greenhouse zone needs ventilation when the air gets too warm, with a switching band so the vents
do not chatter, and its telemetry wants the temperature in kelvin and degrees Fahrenheit. Run the
classic version, which calls OSCAT's `TEMPERATURE` and `HYST`, and the OOP version, which uses the
OSCAT OOP library's `UnitConverter` and `HysteresisSwitch`, and watch the tests take the
ventilation request through a day. You learn how a switching band holds its output, where its
limits sit, and how a component checks the limits it is given.

## What you learn

- A switching band turns its output on above the high limit and off below the low limit, and keeps
  it as it is in between, so a temperature that wanders inside the band does not switch the vents.
- Both limits are strict: exactly 28 °C does not turn the ventilation on, and exactly 18 °C does not
  turn it off.
- A component that takes its limits through a method can check them: `HysteresisSwitch` rejects a
  high limit below the low one, reports it, and keeps the limits it had.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/greenhouse_temperature/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/greenhouse_temperature/non-oop
    PASS [1/2] TEST_PROGRAM::GreenhouseTemperatureClassicConvertsAndRequestsVentilation (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::GreenhouseClassicVentilationHoldsAcrossTheBand (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (4747ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. It converts the zone temperature, 29 °C, and
   gives it to the switch:

    ```st
    TemperatureConversion(C := TemperatureCelsius);
    TemperatureKelvin := TemperatureConversion.YK;
    TemperatureFahrenheit := TemperatureConversion.YF;
    VentilationSwitch(In := TemperatureCelsius, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);
    VentilationRequest := VentilationSwitch.Q;
    ```

    `TEMPERATURE` gives 29 + 273.15 = 302.15 K and 302.15 x 1.8 - 459.67 = 84.2 °F. `HYST` sets `Q`
    above `HIGH_LIMIT`, clears it below `LOW_LIMIT`, and sets `WIN` while the temperature is
    between the two.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/greenhouse_temperature/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/greenhouse_temperature/oop
    PASS [1/7] TEST_PROGRAM::GreenhouseTemperatureOopMatchClassicConversionAndSwitch (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::GreenhouseComponentsCycleThroughDayNightTemperatures (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::GreenhouseHysteresisLatchHoldsAcrossDeadband (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::GreenhouseHysteresisBoundaryValues (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::GreenhouseTwoZonesAreIndependent (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::GreenhouseUnitConverterRoundTrip (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::GreenhouseRejectsInvertedLimits (src/Tests.st) [0ms]
    7 passed, 0 failed, 0 errors (7770ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It sets the components up in its first scan and then
   converts and switches in every scan:

    ```st
    IF NOT Configured THEN
        Converter.Initialize();
        Limits.Low := REAL#18.0;
        Limits.High := REAL#28.0;
        VentilationSwitch.Initialize();
        VentilationSwitch.SetLimits(Limits := Limits);
        Configured := TRUE;
    END_IF;
    TemperatureKelvin := Converter.KelvinFromCelsius(Celsius := TemperatureCelsius);
    TemperatureFahrenheit := Converter.FahrenheitFromCelsius(Celsius := TemperatureCelsius);
    VentilationRequest := VentilationSwitch.Update(MeasuredValue := TemperatureCelsius);
    ```

    `UnitConverter` calls OSCAT's `C_TO_K` and `C_TO_F`; `HysteresisSwitch` takes its limits as a
    `RealRange` and shows `Q` and `Window` as properties.

5. Read `GreenhouseHysteresisLatchHoldsAcrossDeadband` in `oop/src/Tests.st`: each `Update` is one
   scan, and the temperature goes from 17 °C up to 28.5 °C and back down to 17.5 °C.

## What happened

**The band holds the output.** At 17 °C and then 22 °C the ventilation stays off; 28.5 °C turns it
on, and on the way back 22 °C and 19 °C keep it on, inside the band, until 17.5 °C turns it off.
`GreenhouseClassicVentilationHoldsAcrossTheBand` takes `HYST` through the same day. With one
limit and no band, the vents would open above 28 °C and shut as soon as the temperature fell back
to 28 °C, as often as it crossed.

**Strict limits.** `GreenhouseHysteresisBoundaryValues` shows that exactly 18 °C and exactly 28 °C
lie inside the band, and 28.0001 °C turns the ventilation on; the second Try-it moves the day's
peak to exactly 28 °C, and the vents stay shut. The first Try-it raises the low limit to 20 °C, and
19 °C now turns the ventilation off.

**Checked limits.** `GreenhouseRejectsInvertedLimits` gives the switch a high limit of 18 °C and a
low one of 28 °C after the right ones: it reports `ComponentErrorInvalidConfiguration` and keeps
18 to 28 °C, so 20 °C keeps the ventilation on after 29 °C. `HYST` itself would take inverted limits
as a band that works the other way round, on below the high limit and off above the low one; the
component does not let that happen by mistake.

**Blocks or components.** The classic program passes the limits to `HYST` in every call. The OOP
program sets them once, and a second zone is a second switch with limits of its own, as
`GreenhouseTwoZonesAreIndependent` shows.

```mermaid
sequenceDiagram
    participant Main
    participant U as Converter (UnitConverter)
    participant V as VentilationSwitch (HysteresisSwitch)
    Main->>V: SetLimits(18 to 28 C), first scan only
    Main->>U: KelvinFromCelsius(29 C)
    U-->>Main: 302.15 K
    Main->>V: Update(29 C)
    V-->>Main: on above 28 C, off below 18 C, held between
```

## Try it yourself

- Raise the classic test's low limit: in `non-oop/src/Tests.st`, change
  `VentilationSwitch(In := REAL#19.0, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#18.0);` to
  `VentilationSwitch(In := REAL#19.0, HIGH_LIMIT := REAL#28.0, LOW_LIMIT := REAL#20.0);` and run the
  classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/greenhouse_temperature/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::GreenhouseClassicVentilationHoldsAcrossTheBand src/Tests.st:33 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE
    1 passed, 1 failed, 0 errors (4749ms)
    ```

    19 °C is now below the low limit, and the ventilation turns off. Change it back afterwards.
- Make the OOP test's peak exactly 28 °C: in `oop/src/Tests.st`, change
  `VentilationSwitch.Update(MeasuredValue := REAL#28.5)` to
  `VentilationSwitch.Update(MeasuredValue := REAL#28.0)` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/greenhouse_temperature/oop
    ```

    ```text
    FAIL [3/7] TEST_PROGRAM::GreenhouseHysteresisLatchHoldsAcrossDeadband src/Tests.st:78 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE
    6 passed, 1 failed, 0 errors (7625ms)
    ```

    28 °C is not above the high limit, so the ventilation stays off. Change it back afterwards.
- Give the greenhouse a heating band as well, on below 12 °C and off above 15 °C. In the classic
  program, a second `HYST` with `HIGH_LIMIT := REAL#12.0` and `LOW_LIMIT := REAL#15.0` works the
  other way round; in the OOP one, a second switch from 12 to 15 °C gives the heating as `NOT Q`.
  Work out both outputs at 10, 14, 16 and 14 °C again, in that order, before you write the test.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  program holds a converter and a switch, each with one job.
- What the example leaves out: a temperature input (the program keeps 29 °C), the vents and their
  motors, a minimum time open or shut, and an alarm when the temperature stays too high.
- When not to use this: one zone with fixed limits, where the classic calls are shorter; the
  components earn their cost when a second zone or a second band needs the same handling.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
