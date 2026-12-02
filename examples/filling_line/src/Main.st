PROGRAM MainProgram
VAR
    StartCmd : BOOL;
    StopCmd : BOOL;
    LevelRaw : INT;
    FillValveOut : BOOL;
    DrainValveOut : BOOL;
    PumpSpeedOut : INT;

    LevelPct : REAL;
    Ctrl : LevelController;

    FillValve : ValveActuator;
    DrainValve : ValveActuator;
    TransferPump : PumpDrive;
    Fill : IValve;
    Drain : IValve;
    Pump : IPump;
END_VAR

LevelPct := INT_TO_REAL(LevelRaw) * 0.1;

Ctrl(LevelPct := LevelPct, StartCmd := StartCmd, StopCmd := StopCmd);

// The program drives the valves and the pump only through their interfaces, so another function
// block that implements IValve or IPump can take the place of ValveActuator or PumpDrive.
Fill := FillValve;
Drain := DrainValve;
Pump := TransferPump;

IF Ctrl.FillCmd THEN
    Fill.Open();
    Drain.Close();
    Pump.Speed := INT#800;
    Pump.Start();
ELSIF Ctrl.DrainCmd THEN
    Fill.Close();
    Drain.Open();
    Pump.Speed := INT#600;
    Pump.Start();
ELSE
    Fill.Close();
    Drain.Close();
    Pump.Stop();
END_IF;

FillValveOut := Fill.IsOpen;
DrainValveOut := Drain.IsOpen;
IF Pump.IsRunning THEN
    PumpSpeedOut := Pump.Speed;
ELSE
    PumpSpeedOut := INT#0;
END_IF;
END_PROGRAM
