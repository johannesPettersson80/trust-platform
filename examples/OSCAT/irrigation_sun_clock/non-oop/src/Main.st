(* The irrigation program: the controller's clock, OSCAT's RTC_2, gives the calendar the UTC time,
   and watering is allowed between sunset and sunrise. The clock is set once, in the first scan, to
   the time a time server would give, and then runs. *)
PROGRAM Main
VAR
    ConstantsReady : BOOL;
    Clock : RTC_2;
    Configured : BOOL;
    CalendarData : CALENDAR;
    Holidays : ARRAY[0..29] OF HOLIDAY_DATA;
    CalendarCalculator : CALENDAR_CALC;
    WateringAllowed : BOOL;
    LocalDay : INT;
END_VAR

IF NOT Configured THEN
    ConstantsReady := OSCAT_BASIC_Constants();
    CalendarData.DST_EN := TRUE;
    CalendarData.OFFSET := INT#60;
    CalendarData.LANGUAGE := INT#1;
    CalendarData.LATITUDE := REAL#59.3293;
    CalendarData.LONGITUDE := REAL#18.0686;
END_IF;
Clock(SET_RTC := NOT Configured, SDT := DT#2026-07-01-19:55:00, SMS := INT#0, DEN := TRUE, OFS := INT#60);
Configured := TRUE;
CalendarData.UTC := Clock.UDT;
CalendarCalculator(SPE := TRUE, H := REAL#-0.8333333, XCAL := CalendarData, HOLIDAYS := Holidays);
WateringAllowed := CalendarData.NIGHT;
LocalDay := CalendarData.DAY;
END_PROGRAM
