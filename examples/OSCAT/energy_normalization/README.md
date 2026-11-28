# Energy Normalization: Unit Conversion with OSCAT

A site receives its measurements in physical units, energy in joules and wind speed in metres per
second, and its operator panel and historian want watt-hours and kilometres per hour. Run the
classic version, which calls OSCAT's conversion blocks `ENERGY` and `SPEED`, and the OOP version,
which calls the methods of the OSCAT OOP library's `UnitConverter`, and check the conversions
against values worked out by hand. You learn what one call of a conversion block gives, why its
inputs add up, and which calorie OSCAT uses.

## What you learn

- One call of an OSCAT conversion block gives every unit of its family: `ENERGY` gives joules,
  watt-hours and calories, and `SPEED` gives m/s, km/h, knots and miles per hour.
- A conversion block adds its inputs: it is meant to get one of them, with the others left at 0,
  and two inputs at once give their sum.
- OSCAT's calorie is the International Table calorie, 4.1868 J, not the thermochemical one,
  4.184 J; a test with a loose tolerance cannot tell them apart.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/energy_normalization/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/energy_normalization/non-oop
    PASS [1/2] TEST_PROGRAM::EnergyNormalizationClassicUsesConversionBlocks (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::EnergyNormalizationClassicGivesEveryUnitOfOneCall (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (4601ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. It converts 3,600 J and 10 m/s:

    ```st
    EnergyConversion(J := EnergyJoules);
    SpeedConversion(ms := SpeedMetersPerSecond);
    EnergyWattHours := EnergyConversion.YWh;
    SpeedKilometersPerHour := SpeedConversion.Ykmh;
    ```

    `ENERGY` computes `YJ := J + Wh * 3600.0 + C * 4.1868` and from it `YWh` and `YC`; `SPEED`
    computes `Yms` from all four of its inputs, then `Ykmh`, `Ykn` and `Ymh`. The program reads one
    output of each.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/energy_normalization/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/energy_normalization/oop
    PASS [1/7] TEST_PROGRAM::EnergyNormalizationOopUseConverterService (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::EnergyNormalizationConverterDoesNotCacheBetweenCalls (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::EnergyConverterJouleRoundTripIsLossless (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::EnergyConverterSpeedRoundTripIsLossless (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::EnergyConverterHandlesMultipleFamiliesOnOneInstance (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::EnergyConverterZeroInputProducesZeroOutput (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::EnergyConverterTwoInstancesAgree (src/Tests.st) [0ms]
    7 passed, 0 failed, 0 errors (7021ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. One converter makes both conversions:

    ```st
    Converter.Initialize();
    EnergyWattHours := Converter.WattHoursFromJoules(Joule := EnergyJoules);
    SpeedKilometersPerHour := Converter.KilometersPerHourFromMetersPerSecond(Mps := SpeedMetersPerSecond);
    ```

    `UnitConverter` implements the library's `IUnitConverter`. Its energy methods call `ENERGY`
    with one input and the others at 0 and return one output; its speed methods call OSCAT's
    functions `MS_TO_KMH` and `KMH_TO_MS`. Each call names its conversion. The converter keeps no
    result from one call to the next, and `Initialize` only marks it ready.

5. Read `EnergyConverterHandlesMultipleFamiliesOnOneInstance` in `oop/src/Tests.st`: one converter
   gives watt-hours, kilometres per hour and calories in one scan, each checked against a value
   worked out by hand.

## What happened

**One call, every unit.** `ENERGY` with 3,600 J gives 3,600 J, 1 Wh and 3,600 / 4.1868 = 859.85 cal;
`SPEED` with 10 m/s gives 36 km/h, 19.44 knots and 22.37 mph.
`EnergyNormalizationClassicGivesEveryUnitOfOneCall` checks the joules, calories, knots and miles
per hour, and the first test the watt-hours and kilometres per hour. A second unit of the same
family needs no second block, only a second output read.

**The inputs add up.** `ENERGY` converts each of its inputs to joules and adds them, so one call
with 3,600 J and 1 Wh gives 7,200 J, as the first Try-it shows. The energy methods of
`UnitConverter` pass one input and 0 for the others, which leaves no room for that mistake.

**Which calorie.** OSCAT divides by 4.1868 J, the International Table calorie: 4,186.8 J are
1,000 cal, and 4,184 J, a thousand thermochemical calories, are 999.33. The OOP test checks
4,186.8 J to within 0.01 cal; the second Try-it puts 4,184 J back and fails by 0.67 cal, which a
tolerance of 1 cal would have let through.

**Blocks or methods.** The classic program declares one block per family and reads named outputs,
several from one call when it needs them. The OOP converter is one instance with a method per
conversion: a temperature or frequency channel is one more method call and no new declaration.

```mermaid
sequenceDiagram
    participant Main
    participant U as Converter (UnitConverter)
    participant E as ENERGY
    participant K as MS_TO_KMH
    Main->>U: WattHoursFromJoules(3600 J)
    U->>E: J := 3600, C := 0, Wh := 0
    E-->>U: YWh = 1
    Main->>U: KilometersPerHourFromMetersPerSecond(10 m/s)
    U->>K: ms := 10
    K-->>U: 36
```

## Try it yourself

- Give the classic test's energy block a watt-hour as well: in `non-oop/src/Tests.st`, change
  `EnergyConversion(J := REAL#3600.0, C := REAL#0.0, Wh := REAL#0.0);` to
  `EnergyConversion(J := REAL#3600.0, C := REAL#0.0, Wh := REAL#1.0);` and run the classic tests
  again:

    ```bash
    trust-dev test --project examples/OSCAT/energy_normalization/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::EnergyNormalizationClassicGivesEveryUnitOfOneCall src/Tests.st:25 [0ms]
        reason   : ASSERT_NEAR failed: expected 3600, actual 7200, delta 0.009999999776482582, diff 3600
    1 passed, 1 failed, 0 errors (4625ms)
    ```

    The block adds the watt-hour, 3,600 J, to the 3,600 J. Change it back afterwards.
- Convert a thousand thermochemical calories: in `oop/src/Tests.st`, change
  `Converter.CaloriesFromJoules(Joule := REAL#4186.8)` to
  `Converter.CaloriesFromJoules(Joule := REAL#4184.0)` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/energy_normalization/oop
    ```

    ```text
    FAIL [5/7] TEST_PROGRAM::EnergyConverterHandlesMultipleFamiliesOnOneInstance src/Tests.st:92 [0ms]
        reason   : ASSERT_NEAR failed: expected 1000, actual 999.3312377929688, delta 0.009999999776482582, diff 0.66876220703125
    6 passed, 1 failed, 0 errors (6937ms)
    ```

    OSCAT's calorie is 4.1868 J, so 4,184 J are 999.33 cal. Change it back afterwards.
- Show the wind on the Beaufort scale as well: call OSCAT's `MS_TO_BFT` in the classic program
  and `Converter.BeaufortFromMetersPerSecond` in the OOP one. Work out the force for 10 m/s from
  its formula, (10 x 1.196172) to the power 2/3, rounded, before you write the test.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  converter holds the OSCAT block `ENERGY` and calls it, and calls OSCAT's speed functions.
- What the example leaves out: inputs read from a meter (the programs convert constants), a zero
  and span trim per channel, range checks (a negative energy converts to negative watt-hours), and
  counting energy over time.
- When not to use this: one channel in one unit, where `J / 3600.0` is shorter than a method call,
  or channels that each need their own scaling inside the conversion.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
