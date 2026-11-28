FUNCTION_BLOCK PumpPressureModel
(* A simulated pump line, not a plant: called once per 100 ms scan, the discharge pressure settles
   in a first-order lag of 2 s towards 12 bar times the pump's speed, starting from 0 bar. *)
VAR_INPUT
    SpeedPercent : REAL;
END_VAR
VAR_OUTPUT
    PressureBar : REAL;
END_VAR
VAR
    Settled : REAL;
END_VAR
Settled := REAL#12.0 * LIMIT(REAL#0.0, SpeedPercent, REAL#100.0) / REAL#100.0;
PressureBar := PressureBar + (Settled - PressureBar) * REAL#0.1 / REAL#2.0;
END_FUNCTION_BLOCK

FUNCTION_BLOCK ClassicPumpPressureControl
(* The booster's pressure control, called once per 100 ms scan: OSCAT's CTRL_PID, in automatic,
   drives the pump's speed to hold TargetBar on the simulated line, and HYST raises the
   high-pressure alarm above 10 bar and clears it below 3 bar. *)
VAR_INPUT
    TargetBar : REAL := REAL#8.0;
END_VAR
VAR_OUTPUT
    PressureBar : REAL;
    PumpCommandPercent : REAL;
    AlarmActive : BOOL;
END_VAR
VAR
    PressureController : CTRL_PID;
    PressureAlarm : HYST;
    Line : PumpPressureModel;
END_VAR
PressureBar := Line.PressureBar;
PressureController(
    ACT := PressureBar,
    SET_POINT := TargetBar,
    SUP := REAL#0.0,
    OFS := REAL#0.0,
    M_I := REAL#0.0,
    MAN := FALSE,
    RST := FALSE,
    KP := REAL#1.5,
    TN := REAL#1.0,
    TV := REAL#0.0,
    LL := REAL#0.0,
    LH := REAL#100.0
);
PumpCommandPercent := PressureController.Y;
PressureAlarm(In := PressureBar, HIGH_LIMIT := REAL#10.0, LOW_LIMIT := REAL#3.0);
AlarmActive := PressureAlarm.Q;
Line(SpeedPercent := PumpCommandPercent);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Control : ClassicPumpPressureControl;
    TargetBar : REAL := REAL#8.0;
    PressureBar : REAL;
    PumpCommandPercent : REAL;
    AlarmActive : BOOL;
END_VAR

Control(TargetBar := TargetBar);
PressureBar := Control.PressureBar;
PumpCommandPercent := Control.PumpCommandPercent;
AlarmActive := Control.AlarmActive;
END_PROGRAM
