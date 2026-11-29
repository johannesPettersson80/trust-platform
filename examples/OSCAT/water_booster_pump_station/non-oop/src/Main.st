(* The healthy pump with the fewest run seconds, leaving out the pump Exclude (0 leaves none out);
   a tie goes to the lower number, and 0 means that no pump is left. *)
FUNCTION FewestRunSeconds : INT
VAR_INPUT
    Healthy1 : BOOL;
    Healthy2 : BOOL;
    Healthy3 : BOOL;
    Seconds1 : UDINT;
    Seconds2 : UDINT;
    Seconds3 : UDINT;
    Exclude : INT;
END_VAR
VAR
    Fewest : UDINT;
END_VAR

FewestRunSeconds := INT#0;
IF Healthy1 AND Exclude <> INT#1 THEN
    FewestRunSeconds := INT#1;
    Fewest := Seconds1;
END_IF;
IF Healthy2 AND Exclude <> INT#2 AND (FewestRunSeconds = INT#0 OR Seconds2 < Fewest) THEN
    FewestRunSeconds := INT#2;
    Fewest := Seconds2;
END_IF;
IF Healthy3 AND Exclude <> INT#3 AND (FewestRunSeconds = INT#0 OR Seconds3 < Fewest) THEN
    FewestRunSeconds := INT#3;
END_IF;
END_FUNCTION

(* Whether pump Pump (1 to 3) is healthy; FALSE for 0, no pump. *)
FUNCTION PumpHealthy : BOOL
VAR_INPUT
    Pump : INT;
    Fault1 : BOOL;
    Fault2 : BOOL;
    Fault3 : BOOL;
END_VAR

CASE Pump OF
    1: PumpHealthy := NOT Fault1;
    2: PumpHealthy := NOT Fault2;
    3: PumpHealthy := NOT Fault3;
ELSE
    PumpHealthy := FALSE;
END_CASE;
END_FUNCTION

(* The classic booster station, one function block called once per 100 ms scan. Three pumps share
   one speed command. A start picks the lead, the healthy pump with the fewest run seconds, and
   OSCAT's CTRL_PID sets the speed for the header pressure (KP 5 % per bar, TN 2 s). When the lead
   runs at 95 % or more for 10 s, the lag pump, the healthy one with the fewest run seconds after
   the lead, starts; when the speed is at 40 % or less for 10 s, it stops. A faulted lead is
   replaced at once. OSCAT's ONTIME counts each pump's run seconds in the program's counters. A
   start without suction pressure (dry run) or without a healthy pump raises an alarm, counted once
   per occurrence. *)
FUNCTION_BLOCK ClassicBoosterStation
VAR_INPUT
    StartCommand : BOOL;
    SuctionOk : BOOL;
    Pump1Fault : BOOL;
    Pump2Fault : BOOL;
    Pump3Fault : BOOL;
    HeaderPressure : REAL;
    PressureSetpoint : REAL := REAL#4.5;
END_VAR
VAR_IN_OUT
    Pump1Seconds : UDINT;
    Pump2Seconds : UDINT;
    Pump3Seconds : UDINT;
END_VAR
VAR_OUTPUT
    Pump1Run : BOOL;
    Pump2Run : BOOL;
    Pump3Run : BOOL;
    SpeedCommand : REAL;
    LeadPump : INT;
    LagPump : INT;
    AlarmActive : BOOL;
    AlarmCount : INT;
END_VAR
VAR
    PressureControl : CTRL_PID;
    StartLag : TON;
    StopLag : TON;
    Meter1 : ONTIME;
    Meter2 : ONTIME;
    Meter3 : ONTIME;
    Starts1 : UDINT;
    Starts2 : UDINT;
    Starts3 : UDINT;
    Enabled : BOOL;
    WasEnabled : BOOL;
    DryRun : BOOL;
    NoPump : BOOL;
    DryRunEdge : R_TRIG;
    NoPumpEdge : R_TRIG;
END_VAR

Enabled := StartCommand AND SuctionOk;
IF Enabled THEN
    IF NOT WasEnabled OR NOT PumpHealthy(LeadPump, Pump1Fault, Pump2Fault, Pump3Fault) THEN
        LeadPump := FewestRunSeconds(NOT Pump1Fault, NOT Pump2Fault, NOT Pump3Fault,
                                     Pump1Seconds, Pump2Seconds, Pump3Seconds, INT#0);
        IF LagPump = LeadPump THEN
            LagPump := INT#0;
        END_IF;
    END_IF;
    IF NOT PumpHealthy(LagPump, Pump1Fault, Pump2Fault, Pump3Fault) THEN
        LagPump := INT#0;
    END_IF;
    PressureControl(ACT := HeaderPressure, SET_POINT := PressureSetpoint, SUP := REAL#0.0, OFS := REAL#0.0,
                    M_I := REAL#0.0, MAN := FALSE, RST := FALSE, KP := REAL#5.0, TN := REAL#2.0, TV := REAL#0.0,
                    LL := REAL#0.0, LH := REAL#100.0);
    SpeedCommand := PressureControl.Y;
ELSE
    LeadPump := INT#0;
    LagPump := INT#0;
    (* Stopped: the controller is held in reset, so that the next start begins from zero. *)
    PressureControl(RST := TRUE);
    SpeedCommand := REAL#0.0;
END_IF;
WasEnabled := Enabled;

StartLag(IN := LeadPump <> INT#0 AND LagPump = INT#0 AND SpeedCommand >= REAL#95.0, PT := T#10s);
IF StartLag.Q THEN
    LagPump := FewestRunSeconds(NOT Pump1Fault, NOT Pump2Fault, NOT Pump3Fault,
                                Pump1Seconds, Pump2Seconds, Pump3Seconds, LeadPump);
END_IF;
StopLag(IN := LagPump <> INT#0 AND SpeedCommand <= REAL#40.0, PT := T#10s);
IF StopLag.Q THEN
    LagPump := INT#0;
END_IF;

Pump1Run := LeadPump = INT#1 OR LagPump = INT#1;
Pump2Run := LeadPump = INT#2 OR LagPump = INT#2;
Pump3Run := LeadPump = INT#3 OR LagPump = INT#3;
Meter1(IN := Pump1Run, RST := FALSE, SECONDS := Pump1Seconds, CYCLES := Starts1);
Meter2(IN := Pump2Run, RST := FALSE, SECONDS := Pump2Seconds, CYCLES := Starts2);
Meter3(IN := Pump3Run, RST := FALSE, SECONDS := Pump3Seconds, CYCLES := Starts3);

DryRun := StartCommand AND NOT SuctionOk;
NoPump := Enabled AND LeadPump = INT#0;
DryRunEdge(CLK := DryRun);
NoPumpEdge(CLK := NoPump);
IF DryRunEdge.Q THEN
    AlarmCount := AlarmCount + INT#1;
END_IF;
IF NoPumpEdge.Q THEN
    AlarmCount := AlarmCount + INT#1;
END_IF;
AlarmActive := DryRun OR NoPump;
END_FUNCTION_BLOCK

(* The station's program. The run seconds start at 120, 20 and 60 hours. *)
PROGRAM Main
VAR
    Station : ClassicBoosterStation;
    StartCommand : BOOL;
    SuctionOk : BOOL;
    Pump1Fault : BOOL;
    Pump2Fault : BOOL;
    Pump3Fault : BOOL;
    HeaderPressure : REAL;
    Pump1Seconds : UDINT := UDINT#432000;
    Pump2Seconds : UDINT := UDINT#72000;
    Pump3Seconds : UDINT := UDINT#216000;
END_VAR

Station(StartCommand := StartCommand, SuctionOk := SuctionOk, Pump1Fault := Pump1Fault, Pump2Fault := Pump2Fault,
        Pump3Fault := Pump3Fault, HeaderPressure := HeaderPressure, PressureSetpoint := REAL#4.5,
        Pump1Seconds := Pump1Seconds, Pump2Seconds := Pump2Seconds, Pump3Seconds := Pump3Seconds);
END_PROGRAM
