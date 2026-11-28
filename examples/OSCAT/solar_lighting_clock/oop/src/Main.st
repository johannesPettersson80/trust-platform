(* The park's lighting program: the controller's clock, the OSCAT OOP library's RtcClock, gives the
   calendar the UTC time, and the exterior lighting is on between sunset and sunrise. The clock is
   set once, in the first scan, to the time a time server would give, and then runs. *)
PROGRAM Main
VAR
    Rtc : RtcClock;
    Clock : CalendarClock;
    Configured : BOOL;
    ExteriorLightingRequest : BOOL;
    LocalYear : INT;
END_VAR

IF NOT Configured THEN
    Rtc.SetClock(InitialDateTime := DT#2026-04-26-02:50:00, Milliseconds := INT#0, DstEnabled := TRUE, OffsetMinutes := INT#60);
    Clock.Initialize();
    Clock.Configure(
        LocationLatitude := REAL#59.3293,
        LocationLongitude := REAL#18.0686,
        OffsetMinutes := INT#60,
        DstEnabled := TRUE,
        LanguageIndex := INT#1
    );
    Configured := TRUE;
ELSE
    Rtc.Update();
END_IF;
Clock.Update(Utc := Rtc.UtcDateTime);
ExteriorLightingRequest := Clock.Night;
LocalYear := Clock.Year;
END_PROGRAM
