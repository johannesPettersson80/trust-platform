(* The wind alarm program: it shows the anemometer's wind speed as a Beaufort force with OSCAT's
   MS_TO_BFT and raises the wind alarm with HYST: on above 8 m/s, off again below 3 m/s, so a wind
   that drops back to 5 m/s after a gust keeps the alarm on. *)
PROGRAM Main
VAR
    WindAlarm : HYST;
    WindMetersPerSecond : REAL := REAL#10.0;
    BeaufortIndex : INT;
    AlarmActive : BOOL;
END_VAR

BeaufortIndex := MS_TO_BFT(MS := WindMetersPerSecond);
WindAlarm(In := WindMetersPerSecond, HIGH_LIMIT := REAL#8.0, LOW_LIMIT := REAL#3.0);
AlarmActive := WindAlarm.Q;
END_PROGRAM
