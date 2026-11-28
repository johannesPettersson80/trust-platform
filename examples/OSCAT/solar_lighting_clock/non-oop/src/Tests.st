TEST_PROGRAM SolarLightingClockClassicCalculatesLocalCalendar
VAR
    ConstantsReady : BOOL;
    CalendarData : CALENDAR;
    Holidays : ARRAY[0..29] OF HOLIDAY_DATA;
    CalendarCalculator : CALENDAR_CALC;
END_VAR

ConstantsReady := OSCAT_BASIC_Constants();
CalendarData.UTC := DT#2026-04-26-10:00:00;
CalendarData.DST_EN := TRUE;
CalendarData.OFFSET := INT#60;
CalendarData.LANGUAGE := INT#1;
CalendarData.LATITUDE := REAL#59.3293;
CalendarData.LONGITUDE := REAL#18.0686;
CalendarCalculator(SPE := TRUE, H := REAL#-0.8333333, XCAL := CalendarData, HOLIDAYS := Holidays);

ASSERT_TRUE(IN := ConstantsReady);
ASSERT_EQUAL(EXPECTED := INT#2026, ACTUAL := CalendarData.YEAR);
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := CalendarData.MONTH);
ASSERT_EQUAL(EXPECTED := INT#26, ACTUAL := CalendarData.DAY);
END_TEST_PROGRAM

(* Dawn in simulated time, one second a cycle, the program's task interval: the controller's clock
   is set to 02:50 UTC on 26 April 2026, 04:50 in Stockholm with summer time. NOAA's solar
   equations give sunrise at 05:05.6 and sunset at 20:27.1 local time there that day, with the
   -0.8333 degree horizon the program uses. OSCAT's simplified sun is "accurate within a few
   minutes"; in April its declination makes the day about ten minutes longer than NOAA's (04:59:38
   and 20:30:46), so the test allows 8 minutes either way. The lights are on at 04:50:01 and 04:55
   and off at 05:15. Catches lights that ignore summer time or the offset, sun times in UTC compared
   with local time, and a clock that does not run. *)
{attribute 'test_cycle' := 'T#1s'}
TEST_PROGRAM SolarLightingClockClassicSwitchesTheLightsOffAtDawn
VAR
    Clock : RTC_2;
    CalendarData : CALENDAR;
    Holidays : ARRAY[0..29] OF HOLIDAY_DATA;
    CalendarCalculator : CALENDAR_CALC;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    OSCAT_BASIC_Constants();
    CalendarData.DST_EN := TRUE;
    CalendarData.OFFSET := INT#60;
    CalendarData.LANGUAGE := INT#1;
    CalendarData.LATITUDE := REAL#59.3293;
    CalendarData.LONGITUDE := REAL#18.0686;
END_IF;
Clock(SET_RTC := Cycle = 1, SDT := DT#2026-04-26-02:50:00, SMS := INT#0, DEN := TRUE, OFS := INT#60);
CalendarData.UTC := Clock.UDT;
CalendarCalculator(SPE := TRUE, H := REAL#-0.8333333, XCAL := CalendarData, HOLIDAYS := Holidays);
IF Cycle = 2 THEN
    ASSERT_EQUAL(EXPECTED := DT#2026-04-26-02:50:01, ACTUAL := CalendarData.UTC);
    ASSERT_TRUE(IN := CalendarData.NIGHT);
    ASSERT_TRUE(IN := CalendarData.SUN_RISE >= TOD#04:57:00 AND CalendarData.SUN_RISE <= TOD#05:14:00);
    ASSERT_TRUE(IN := CalendarData.SUN_SET >= TOD#20:19:00 AND CalendarData.SUN_SET <= TOD#20:36:00);
ELSIF Cycle = 301 THEN
    ASSERT_TRUE(IN := CalendarData.NIGHT);
ELSIF Cycle = 1501 THEN
    ASSERT_FALSE(IN := CalendarData.NIGHT);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
