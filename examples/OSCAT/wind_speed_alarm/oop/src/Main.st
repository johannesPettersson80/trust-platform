(* The wind alarm program: the OSCAT OOP library's UnitConverter shows the wind speed as a Beaufort
   force and its HysteresisSwitch raises the wind alarm above 8 m/s and clears it below 3 m/s. Both
   are set up once, in the first scan. *)
PROGRAM Main
VAR
    Converter : UnitConverter;
    WindAlarm : HysteresisSwitch;
    AlarmLimits : RealRange;
    Configured : BOOL;
    WindMetersPerSecond : REAL := REAL#10.0;
    BeaufortIndex : INT;
    AlarmActive : BOOL;
END_VAR

IF NOT Configured THEN
    Converter.Initialize();
    AlarmLimits.Low := REAL#3.0;
    AlarmLimits.High := REAL#8.0;
    WindAlarm.Initialize();
    WindAlarm.SetLimits(Limits := AlarmLimits);
    Configured := TRUE;
END_IF;
BeaufortIndex := Converter.BeaufortFromMetersPerSecond(Mps := WindMetersPerSecond);
AlarmActive := WindAlarm.Update(MeasuredValue := WindMetersPerSecond);
END_PROGRAM
