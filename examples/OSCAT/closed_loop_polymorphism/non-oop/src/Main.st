FUNCTION_BLOCK PressureLoopModel
(* A simulated pressure loop, not a plant: called once per 100 ms scan, the pressure settles in a
   first-order lag of 5 s towards 10 bar times the valve's opening, starting from 4 bar. *)
VAR_INPUT
    ValvePercent : REAL;
END_VAR
VAR_OUTPUT
    PressureBar : REAL := REAL#4.0;
END_VAR
VAR
    Settled : REAL;
END_VAR
Settled := REAL#10.0 * LIMIT(REAL#0.0, ValvePercent, REAL#100.0) / REAL#100.0;
PressureBar := PressureBar + (Settled - PressureBar) * REAL#0.1 / REAL#5.0;
END_FUNCTION_BLOCK

FUNCTION_BLOCK ClassicPressureControl
(* The pressure control, called once per 100 ms scan: OSCAT's PI or PID controller, chosen by
   UsePid, drives the valve to hold the pressure at 7 bar. *)
VAR_INPUT
    UsePid : BOOL;
END_VAR
VAR_OUTPUT
    PressureBar : REAL;
    ValveCommand : REAL;
    CommandLimited : BOOL;
END_VAR
VAR
    PiLoop : CTRL_PI;
    PidLoop : CTRL_PID;
    Line : PressureLoopModel;
END_VAR

PressureBar := Line.PressureBar;
IF UsePid THEN
    PidLoop(
        ACT := PressureBar,
        SET_POINT := REAL#7.0,
        SUP := REAL#0.0,
        OFS := REAL#0.0,
        M_I := REAL#0.0,
        MAN := FALSE,
        RST := FALSE,
        KP := REAL#1.5,
        TN := REAL#1.0,
        TV := REAL#0.2,
        LL := REAL#0.0,
        LH := REAL#100.0
    );
    ValveCommand := PidLoop.Y;
    CommandLimited := PidLoop.LIM;
ELSE
    PiLoop(
        ACT := PressureBar,
        SET_POINT := REAL#7.0,
        SUP := REAL#0.0,
        OFS := REAL#0.0,
        M_I := REAL#0.0,
        MAN := FALSE,
        RST := FALSE,
        KP := REAL#1.5,
        KI := REAL#1.0,
        LL := REAL#0.0,
        LH := REAL#100.0
    );
    ValveCommand := PiLoop.Y;
    CommandLimited := PiLoop.LIM;
END_IF;
Line(ValvePercent := ValveCommand);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    UsePid : BOOL := FALSE;
    Control : ClassicPressureControl;
END_VAR

Control(UsePid := UsePid);
END_PROGRAM
