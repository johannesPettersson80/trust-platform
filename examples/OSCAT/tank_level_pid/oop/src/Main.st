FUNCTION_BLOCK TankLevelModel
(* A simulated tank, not a plant: called once per 100 ms scan, the level, in % of the tank, settles
   in a first-order lag of 20 s towards 1.25 times the inlet valve's opening, as a gravity outlet
   drains more the fuller the tank; it starts at StartPercent. *)
VAR_INPUT
    ValvePercent : REAL;
    StartPercent : REAL;
END_VAR
VAR_OUTPUT
    LevelPercent : REAL;
END_VAR
VAR
    Started : BOOL;
END_VAR
IF NOT Started THEN
    LevelPercent := StartPercent;
    Started := TRUE;
END_IF;
LevelPercent := LevelPercent + (REAL#1.25 * LIMIT(REAL#0.0, ValvePercent, REAL#100.0) - LevelPercent) * REAL#0.1 / REAL#20.0;
END_FUNCTION_BLOCK

(* The tank's level control: the simulated tank advances with the last command, and the OSCAT OOP
   library's PidController, in automatic (KP 2 % per %, TN 10 s), works out the inlet valve's
   opening for the target level. *)
FUNCTION_BLOCK TankLevelControl
VAR
    TankController : PidController;
    Tank : TankLevelModel;
    LevelValue : REAL;
    CommandValue : REAL;
END_VAR

METHOD PUBLIC Initialize
VAR
    Limits : RealRange;
    Gains : PidGains;
END_VAR
Limits.Low := REAL#0.0;
Limits.High := REAL#100.0;
Gains.Kp := REAL#2.0;
Gains.Tn := REAL#10.0;
Gains.Tv := REAL#0.0;
TankController.Initialize();
TankController.Configure(
    Gains := Gains,
    Limits := Limits,
    SupervisionBand := REAL#0.0,
    Offset := REAL#0.0
);
END_METHOD

METHOD PUBLIC Update : REAL
VAR_INPUT
    TargetLevelPercent : REAL;
END_VAR
Tank(ValvePercent := CommandValue, StartPercent := REAL#42.0);
LevelValue := Tank.LevelPercent;
CommandValue := TankController.Update(Actual := LevelValue, Target := TargetLevelPercent);
Update := CommandValue;
END_METHOD

PUBLIC PROPERTY LevelPercent : REAL
GET
    LevelPercent := LevelValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ValveCommandPercent : REAL
GET
    ValveCommandPercent := CommandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY CommandLimited : BOOL
GET
    CommandLimited := TankController.Limited;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The tank's program: it sets the control up in its first scan and runs it in every scan. *)
PROGRAM Main
VAR
    Control : TankLevelControl;
    Configured : BOOL;
    TargetLevelPercent : REAL := REAL#75.0;
    LevelPercent : REAL;
    ValveCommandPercent : REAL;
    CommandLimited : BOOL;
END_VAR

IF NOT Configured THEN
    Control.Initialize();
    Configured := TRUE;
END_IF;
ValveCommandPercent := Control.Update(TargetLevelPercent := TargetLevelPercent);
LevelPercent := Control.LevelPercent;
CommandLimited := Control.CommandLimited;
END_PROGRAM
