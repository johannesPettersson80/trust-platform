TEST_PROGRAM IrrigationSunClockClassicCalculatesSummerDate
VAR
    ConstantsReady : BOOL;
    CalendarData : CALENDAR;
    Holidays : ARRAY[0..29] OF HOLIDAY_DATA;
    CalendarCalculator : CALENDAR_CALC;
END_VAR

ConstantsReady := OSCAT_BASIC_Constants();
CalendarData.UTC := DT#2026-07-01-02:00:00;
CalendarData.DST_EN := TRUE;
CalendarData.OFFSET := INT#60;
CalendarData.LANGUAGE := INT#1;
CalendarData.LATITUDE := REAL#59.3293;
CalendarData.LONGITUDE := REAL#18.0686;
CalendarCalculator(SPE := TRUE, H := REAL#-0.8333333, XCAL := CalendarData, HOLIDAYS := Holidays);

ASSERT_TRUE(IN := ConstantsReady);
ASSERT_EQUAL(EXPECTED := INT#2026, ACTUAL := CalendarData.YEAR);
ASSERT_EQUAL(EXPECTED := INT#7, ACTUAL := CalendarData.MONTH);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := CalendarData.DAY);
END_TEST_PROGRAM

(* The watering window in simulated time, one second a cycle, the program's task interval: the
   controller's clock is set to 19:55 UTC on 1 July 2026, 21:55 in Stockholm with summer time. NOAA's solar equations give
   sunrise at 03:35 and sunset at 22:06 local time there that day, with the -0.8333 degree horizon
   the program uses; OSCAT's simplified sun is "accurate within a few minutes", so the test allows
   5 minutes either way. Watering is not allowed at 21:55:01 and 21:59 and is allowed at 22:15.
   Catches a calendar that ignores summer time or the offset, which moves sunset by an hour or
   two, sun times in UTC compared with local time, and a clock that does not run. *)
{attribute 'test_cycle' := 'T#1s'}
TEST_PROGRAM IrrigationSunClockClassicAllowsWateringAfterSunset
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
Clock(SET_RTC := Cycle = 1, SDT := DT#2026-07-01-19:55:00, SMS := INT#0, DEN := TRUE, OFS := INT#60);
CalendarData.UTC := Clock.UDT;
CalendarCalculator(SPE := TRUE, H := REAL#-0.8333333, XCAL := CalendarData, HOLIDAYS := Holidays);
IF Cycle = 2 THEN
    ASSERT_EQUAL(EXPECTED := DT#2026-07-01-19:55:01, ACTUAL := CalendarData.UTC);
    ASSERT_FALSE(IN := CalendarData.NIGHT);
    ASSERT_TRUE(IN := CalendarData.SUN_RISE >= TOD#03:30:00 AND CalendarData.SUN_RISE <= TOD#03:40:00);
    ASSERT_TRUE(IN := CalendarData.SUN_SET >= TOD#22:01:00 AND CalendarData.SUN_SET <= TOD#22:11:00);
ELSIF Cycle = 241 THEN
    ASSERT_FALSE(IN := CalendarData.NIGHT);
ELSIF Cycle = 1201 THEN
    ASSERT_TRUE(IN := CalendarData.NIGHT);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
