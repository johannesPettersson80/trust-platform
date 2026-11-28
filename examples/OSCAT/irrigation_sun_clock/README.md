# Irrigation Sun Clock: Watering Between Sunset and Sunrise

A garden's irrigation may run only at night, when less water evaporates. Run the classic version,
which feeds OSCAT's `CALENDAR_CALC` from its software clock `RTC_2`, and the OOP version, which
uses the OSCAT OOP library's `RtcClock` and `CalendarClock`, and watch a test in simulated time take
the controller's clock across sunset in Stockholm on 1 July 2026. You learn how OSCAT works out
sunrise and sunset for a place and a date, how local time and summer time enter, and what a
program's clock must do for the night flag to change.

## What you learn

- `CALENDAR_CALC` turns a UTC time into local time, with the offset and summer time, and works out
  the day's sunrise and sunset for a latitude and longitude; `NIGHT` is TRUE before sunrise and
  after sunset, local time.
- OSCAT's sun is simplified and "accurate within a few minutes": for Stockholm on 1 July it gives
  03:37:58 and 22:04:56, where NOAA's solar equations give 03:35 and 22:06.
- The calendar only moves when the time it is given moves: a program needs a running clock, set
  once, and OSCAT's `RTC_2` runs on the PLC's millisecond timer when it is called at least once a
  second.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/irrigation_sun_clock/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/irrigation_sun_clock/non-oop
    PASS [1/2] TEST_PROGRAM::IrrigationSunClockClassicCalculatesSummerDate (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::IrrigationSunClockClassicAllowsWateringAfterSunset (src/Tests.st) [6ms]
    2 passed, 0 failed, 0 errors (7411ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. In its first scan it fills in the site:
   latitude 59.3293, longitude 18.0686, an offset of 60 minutes and summer time. Then, in every
   scan:

    ```st
    Clock(SET_RTC := NOT Configured, SDT := DT#2026-07-01-19:55:00, SMS := INT#0, DEN := TRUE, OFS := INT#60);
    Configured := TRUE;
    CalendarData.UTC := Clock.UDT;
    CalendarCalculator(SPE := TRUE, H := REAL#-0.8333333, XCAL := CalendarData, HOLIDAYS := Holidays);
    WateringAllowed := CalendarData.NIGHT;
    ```

    `RTC_2` is set in the first scan, to the time a time server would give, and then runs. `H` is
    the horizon in degrees: -0.8333 counts the sun as risen when its upper edge appears, through
    the atmosphere's refraction.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/irrigation_sun_clock/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/irrigation_sun_clock/oop
    PASS [1/7] TEST_PROGRAM::IrrigationSunClockComponentMatchesClassicSummerDate (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::IrrigationSunClockTracksDifferentDatesOnSameInstance (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::IrrigationSunClockSweepsAcrossDaysWithoutStaleState (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::IrrigationSunClockTwoSitesAreIndependent (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::IrrigationSunClockAcceptsRuntimeReconfigure (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::IrrigationSunClockSnapshotIsReadyAfterInitialize (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::IrrigationSunClockAllowsWateringAfterSunset (src/Tests.st) [7ms]
    7 passed, 0 failed, 0 errors (11073ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It sets the clock and the calendar up once, then in
   every scan advances the clock and gives the calendar its time:

    ```st
    ELSE
        Rtc.Update();
    END_IF;
    Clock.Update(Utc := Rtc.UtcDateTime);
    WateringAllowed := Clock.Night;
    LocalDay := Clock.Day;
    ```

    `RtcClock` calls `RTC_2`, and `CalendarClock` calls `CALENDAR_CALC` and shows its fields as
    properties: `Night`, `Sunrise`, `Sunset`, `Day` and the rest.

5. Read `IrrigationSunClockAllowsWateringAfterSunset` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#1s'}`, the program's task interval, and `TEST_FINISHED()` it runs
   once per second in simulated time from 19:55 UTC, 21:55 local time, for 1,201 cycles.

## What happened

**Local time and the sun.** 19:55 UTC is 21:55 in Stockholm: UTC plus the 60-minute offset plus an
hour of summer time. The sun times come out in local time too, so they compare directly with the
local time of day. The second Try-it switches summer time off in the OOP test, and the sun times
move an hour earlier, out of the window the test allows.

**A few minutes' accuracy.** OSCAT's sun takes its declination from one sine of the day of the
year, a simplification its own description calls accurate within a few minutes. The test allows 5 minutes either way around
NOAA's 03:35 and 22:06, and checks the night flag well away from sunset: no watering at 21:55:01
and 21:59, watering at 22:15. The first Try-it moves the check from 21:59 to 22:09, past OSCAT's
sunset at 22:04:56, and the test finds watering allowed there.

**A running clock.** The program used to give the calendar one fixed instant, so nothing ever
changed. `RTC_2` adds the PLC timer's milliseconds and steps its date and time a second at a time:
it must be called at least once a second, which the program's task interval of 1 s does, and the
test's cycles of 1 s too. Called less often, it falls behind.

**Blocks or components.** The classic program fills in the `CALENDAR` structure itself and calls
the two blocks. The OOP program configures `CalendarClock` with named arguments and reads named
properties, and a second site is a second clock, as `IrrigationSunClockTwoSitesAreIndependent`
shows.

```mermaid
sequenceDiagram
    participant Main
    participant R as Rtc (RtcClock)
    participant C as Clock (CalendarClock)
    Main->>R: SetClock(19:55 UTC), first scan only
    Main->>R: Update(), every scan
    Main->>C: Update(Utc := Rtc.UtcDateTime)
    C-->>Main: Night: before 03:37:58 or after 22:04:56 local
```

## Try it yourself

- Check the classic test's evening later: in `non-oop/src/Tests.st`, change
  `ELSIF Cycle = 241 THEN` to `ELSIF Cycle = 841 THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/irrigation_sun_clock/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::IrrigationSunClockClassicAllowsWateringAfterSunset src/Tests.st:59 [4ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 841, t = T#840s)
    1 passed, 1 failed, 0 errors (7389ms)
    ```

    Cycle 841 is 22:09 local time, after OSCAT's sunset, and watering is already allowed. Change it
    back afterwards.
- Switch summer time off in the OOP test: in `oop/src/Tests.st`, change
  `OffsetMinutes := INT#60, DstEnabled := TRUE, LanguageIndex := INT#1);` to
  `OffsetMinutes := INT#60, DstEnabled := FALSE, LanguageIndex := INT#1);` and run the OOP tests
  again:

    ```bash
    trust-dev test --project examples/OSCAT/irrigation_sun_clock/oop
    ```

    ```text
    FAIL [7/7] TEST_PROGRAM::IrrigationSunClockAllowsWateringAfterSunset src/Tests.st:221 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 2, t = T#1s)
    6 passed, 1 failed, 0 errors (11086ms)
    ```

    Without summer time, local time is UTC plus one hour, and sunrise moves to about 02:38, outside
    the window. Change it back afterwards.
- Water for a fixed time only: start a two-hour watering at sunset with a timer, and work out at
  which local time it ends on 1 July before you write the test.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  program holds a clock and a calendar, each with one job.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: setting the clock from a time server, or from `CURRENT_DT()`, which
  reads the host's clock and warns that replay does not control it (specification 28 §5); a valve
  output and a watering time; soil moisture and rain.
- When not to use this: a site that waters on a fixed schedule all year, where a time switch is
  enough; the sun clock earns its place when watering follows daylight through the seasons.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
