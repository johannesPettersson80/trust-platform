FUNCTION_BLOCK ZoneModel
(* A simulated climate cabinet, not a room: called once per 100 ms scan, its temperature settles in
   a first-order lag of 20 s towards 15 C ambient plus 0.15 K per % of heating, starting at StartC. *)
VAR_INPUT
    HeaterPercent : REAL;
    StartC : REAL;
END_VAR
VAR_OUTPUT
    TemperatureC : REAL;
END_VAR
VAR
    Started : BOOL;
    Settled : REAL;
END_VAR
IF NOT Started THEN
    TemperatureC := StartC;
    Started := TRUE;
END_IF;
Settled := REAL#15.0 + REAL#0.15 * LIMIT(REAL#0.0, HeaterPercent, REAL#100.0);
TemperatureC := TemperatureC + (Settled - TemperatureC) * REAL#0.1 / REAL#20.0;
END_FUNCTION_BLOCK

FUNCTION_BLOCK ClassicZoneControl
(* One zone's control, called once per 100 ms scan: the simulated cabinet advances with the last
   command, OSCAT's FT_PT1 smooths its temperature (1 s), CTRL_PID in automatic (KP 20 % per K,
   TN 20 s) works out the heating, and the zone alarms outside 5 to 30 C. *)
VAR_INPUT
    TargetC : REAL;
    StartC : REAL;
END_VAR
VAR_OUTPUT
    FilteredC : REAL;
    HeaterCommand : REAL;
    Alarm : BOOL;
END_VAR
VAR
    Cabinet : ZoneModel;
    Filter : FT_PT1;
    Controller : CTRL_PID;
END_VAR
Cabinet(HeaterPercent := HeaterCommand, StartC := StartC);
Filter(in := Cabinet.TemperatureC, T := T#1s, K := REAL#1.0);
FilteredC := Filter.out;
Controller(ACT := FilteredC, SET_POINT := TargetC, SUP := REAL#0.0, OFS := REAL#0.0, M_I := REAL#0.0, MAN := FALSE, RST := FALSE, KP := REAL#20.0, TN := REAL#20.0, TV := REAL#0.0, LL := REAL#0.0, LH := REAL#100.0);
HeaterCommand := Controller.Y;
Alarm := (FilteredC < REAL#5.0) OR (FilteredC > REAL#30.0);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    ZoneA : ClassicZoneControl;
    ZoneB : ClassicZoneControl;
    ZoneACommand : REAL;
    ZoneBCommand : REAL;
    AnyAlarm : BOOL;
END_VAR

ZoneA(TargetC := REAL#23.0, StartC := REAL#21.0);
ZoneB(TargetC := REAL#22.0, StartC := REAL#18.0);
ZoneACommand := ZoneA.HeaterCommand;
ZoneBCommand := ZoneB.HeaterCommand;
AnyAlarm := ZoneA.Alarm OR ZoneB.Alarm;
END_PROGRAM
