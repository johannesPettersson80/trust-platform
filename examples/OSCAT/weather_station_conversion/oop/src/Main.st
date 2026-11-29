(* The weather station program: the OSCAT OOP library's UnitConverter gives the Beaufort force and
   its AutomationContext the compass point of the wind vane's heading, one of sixteen. Both are set
   up once, in the first scan. *)
PROGRAM Main
VAR
    Context : AutomationContext;
    Converter : UnitConverter;
    Configured : BOOL;
    WindMetersPerSecond : REAL := REAL#10.0;
    WindDegrees : REAL := REAL#90.0;
    BeaufortIndex : INT;
    WindDirection : STRING[3];
END_VAR

IF NOT Configured THEN
    Context.Initialize();
    Context.LoadConstants();
    Converter.Initialize();
    Configured := TRUE;
END_IF;
BeaufortIndex := Converter.BeaufortFromMetersPerSecond(Mps := WindMetersPerSecond);
WindDirection := Context.DirectionName(Degrees := WindDegrees);
END_PROGRAM
