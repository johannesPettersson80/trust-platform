# Solar Lighting Clock: Park Lights from Dusk to Dawn

A park's exterior lighting must be on from dusk to dawn, and in Stockholm the sun sets after 22:00
in June and before 15:00 in December. Run the classic version, which feeds OSCAT's `CALENDAR_CALC`
from its software clock `RTC_2`, and the OOP version, which uses the OSCAT OOP library's
`RtcClock` and `CalendarClock`, and watch a test in simulated time take the controller's clock
through dawn on 26 April 2026. You learn how a sun clock switches lights without a timetable, how
accurate OSCAT's sun is in spring, and why the program needs a running clock.

## What you learn

- `CALENDAR_CALC` works out the day's sunrise and sunset for a place, in local time with summer
  time, and its `NIGHT` flag switches the lights: on before sunrise and after sunset.
- OSCAT's sun is simplified: in April its day comes out about ten minutes longer than NOAA's, with
  sunrise at 04:59:38 where NOAA gives 05:05.6, which a lighting control can live with.
- The calendar only moves when its time moves: the program runs OSCAT's `RTC_2`, set once and
  called at least once a second.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/solar_lighting_clock/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/solar_lighting_clock/non-oop
    PASS [1/2] TEST_PROGRAM::SolarLightingClockClassicCalculatesLocalCalendar (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::SolarLightingClockClassicSwitchesTheLightsOffAtDawn (src/Tests.st) [9ms]
    2 passed, 0 failed, 0 errors (7213ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. In its first scan it fills in the park's site:
   latitude 59.3293, longitude 18.0686, an offset of 60 minutes and summer time. Then, in every
   scan:

    ```st
    Clock(SET_RTC := NOT Configured, SDT := DT#2026-04-26-02:50:00, SMS := INT#0, DEN := TRUE, OFS := INT#60);
    Configured := TRUE;
    CalendarData.UTC := Clock.UDT;
    CalendarCalculator(SPE := TRUE, H := REAL#-0.8333333, XCAL := CalendarData, HOLIDAYS := Holidays);
    ExteriorLightingRequest := CalendarData.NIGHT;
    ```

    The clock starts at 02:50 UTC, 04:50 local time, the time a time server would give, and runs.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/solar_lighting_clock/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/solar_lighting_clock/oop
    PASS [1/7] TEST_PROGRAM::SolarLightingClockComponentMatchesClassicCalendar (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::SolarLightingClockTracksTimeOfDayChanges (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::SolarLightingClockNightAtMidnightDayAtMidday (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::SolarLightingClockInstancesAreIndependent (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::SolarLightingClockReconfiguresWithoutReinitialize (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::SolarLightingClockIdempotentForSameUtc (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::SolarLightingClockSwitchesTheLightsOffAtDawn (src/Tests.st) [10ms]
    7 passed, 0 failed, 0 errors (10960ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. It sets the `RtcClock` and the `CalendarClock` up once,
   then in every scan advances the clock and gives the calendar its time:

    ```st
    ELSE
        Rtc.Update();
    END_IF;
    Clock.Update(Utc := Rtc.UtcDateTime);
    ExteriorLightingRequest := Clock.Night;
    LocalYear := Clock.Year;
    ```

5. Read `SolarLightingClockSwitchesTheLightsOffAtDawn` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#1s'}`, the program's task interval, and `TEST_FINISHED()` it runs
   once per second in simulated time from 04:50 local time, for 1,501 cycles.

## What happened

**Lights by the sun.** The lights are on at 04:50:01 and at 04:55, before sunrise, and off at
05:15, after it. Nobody set a switching time: the calendar worked sunrise out for the date and the
place. The first Try-it checks for the lights off at 04:58, and they are still on.

**How accurate.** OSCAT's sun takes its declination from one sine of the day of the year. In
April that makes the day about ten minutes longer than NOAA's: sunrise at 04:59:38 against 05:05.6,
sunset at 20:30:46 against 20:27.1. The test allows 8 minutes either way. That is close enough for
lights, and it still catches the errors that matter: without summer time, or with the sun times
compared in UTC, they would be off by an hour or two.

**A different place.** The second Try-it moves the park to Rome, at 41.9° north: the sun rises
there more than an hour later on the local clock, and the test's window for Stockholm fails at
once.

**Blocks or components.** The classic program fills in the `CALENDAR` structure and calls the two
blocks; the OOP program configures `CalendarClock` with named arguments and reads `Night`. A second
site is a second clock, as `SolarLightingClockInstancesAreIndependent` shows.

```mermaid
sequenceDiagram
    participant Main
    participant R as Rtc (RtcClock)
    participant C as Clock (CalendarClock)
    Main->>R: SetClock(02:50 UTC), first scan only
    Main->>R: Update(), every scan
    Main->>C: Update(Utc := Rtc.UtcDateTime)
    C-->>Main: Night: before 04:59:38 or after 20:30:46 local
```

## Try it yourself

- Check for the lights off earlier: in `non-oop/src/Tests.st`, change `ELSIF Cycle = 1501 THEN` to
  `ELSIF Cycle = 481 THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/solar_lighting_clock/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::SolarLightingClockClassicSwitchesTheLightsOffAtDawn src/Tests.st:62 [3ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 481, t = T#480s)
    1 passed, 1 failed, 0 errors (7399ms)
    ```

    Cycle 481 is 04:58 local time, before OSCAT's sunrise, and the lights are still on. Change it
    back afterwards.
- Move the park to Rome: in `oop/src/Tests.st`, change
  `LocationLatitude := REAL#59.3293, LocationLongitude := REAL#18.0686` to
  `LocationLatitude := REAL#41.9028, LocationLongitude := REAL#12.4964` and run the OOP tests
  again:

    ```bash
    trust-dev test --project examples/OSCAT/solar_lighting_clock/oop
    ```

    ```text
    FAIL [7/7] TEST_PROGRAM::SolarLightingClockSwitchesTheLightsOffAtDawn src/Tests.st:217 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 2, t = T#1s)
    6 passed, 1 failed, 0 errors (11101ms)
    ```

    Rome's sunrise does not fall in Stockholm's window. Change it back afterwards.
- Many parks switch the lights on a little before sunset, at civil dusk, with the sun 6° below the
  horizon: call `CALENDAR_CALC` with `H := REAL#-6.0` and work out from NOAA's equations how much
  earlier the lights come on that evening.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  program holds a clock and a calendar, each with one job.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: setting the clock from a time server; a light sensor that overrides
  the calendar on a dark day; switching groups of lights off late at night.
- When not to use this: lighting that a building management system already schedules, or a site
  where a photocell alone is enough.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`
  and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
