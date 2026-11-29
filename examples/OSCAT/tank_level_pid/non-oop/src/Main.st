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

FUNCTION_BLOCK ClassicTankLevelControl
(* The tank's level control, called once per 100 ms scan: the simulated tank advances with the last
   command, and OSCAT's CTRL_PID in automatic (KP 2 % per %, TN 10 s) works out the inlet valve's
   opening for the target level. *)
VAR_INPUT
    TargetLevelPercent : REAL := REAL#75.0;
END_VAR
VAR_OUTPUT
    LevelPercent : REAL;
    ValveCommandPercent : REAL;
    CommandLimited : BOOL;
END_VAR
VAR
    TankController : CTRL_PID;
    Tank : TankLevelModel;
END_VAR
Tank(ValvePercent := ValveCommandPercent, StartPercent := REAL#42.0);
LevelPercent := Tank.LevelPercent;
TankController(
    ACT := LevelPercent,
    SET_POINT := TargetLevelPercent,
    SUP := REAL#0.0,
    OFS := REAL#0.0,
    M_I := REAL#0.0,
    MAN := FALSE,
    RST := FALSE,
    KP := REAL#2.0,
    TN := REAL#10.0,
    TV := REAL#0.0,
    LL := REAL#0.0,
    LH := REAL#100.0
);
ValveCommandPercent := TankController.Y;
CommandLimited := TankController.LIM;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Control : ClassicTankLevelControl;
    TargetLevelPercent : REAL := REAL#75.0;
    LevelPercent : REAL;
    ValveCommandPercent : REAL;
END_VAR

Control(TargetLevelPercent := TargetLevelPercent);
LevelPercent := Control.LevelPercent;
ValveCommandPercent := Control.ValveCommandPercent;
END_PROGRAM
