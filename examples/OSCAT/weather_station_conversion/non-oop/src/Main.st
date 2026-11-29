(* The weather station program: it converts the anemometer's wind speed to the Beaufort force and
   the wind vane's heading to one of sixteen compass points, with OSCAT's MS_TO_BFT and DEG_TO_DIR.
   DEG_TO_DIR's N counts "digits": 1 gives N, E, S and W, 2 eight points, 3 sixteen. *)
PROGRAM Main
VAR
    ConstantsReady : BOOL;
    WindMetersPerSecond : REAL := REAL#10.0;
    WindDegrees : INT := INT#90;
    BeaufortIndex : INT;
    WindDirection : STRING[3];
END_VAR

ConstantsReady := OSCAT_BASIC_Constants();
BeaufortIndex := MS_TO_BFT(MS := WindMetersPerSecond);
WindDirection := DEG_TO_DIR(DEG := WindDegrees, N := INT#3, L := INT#1);
END_PROGRAM
