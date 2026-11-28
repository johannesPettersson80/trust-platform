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

(* The booster's pressure control: the OSCAT OOP library's PidController, in automatic, drives the
   pump's speed to hold the target on the simulated line, and its HysteresisSwitch raises the
   high-pressure alarm above 10 bar and clears it below 3 bar. *)
FUNCTION_BLOCK PumpPressureControl
VAR
    PressureController : PidController;
    PressureAlarm : HysteresisSwitch;
    Line : PumpPressureModel;
    PressureValue : REAL;
    CommandValue : REAL;
    AlarmValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
VAR
    ControllerLimits : RealRange;
    ControllerGains : PidGains;
    AlarmLimits : RealRange;
END_VAR
ControllerLimits.Low := REAL#0.0;
ControllerLimits.High := REAL#100.0;
ControllerGains.Kp := REAL#1.5;
ControllerGains.Tn := REAL#1.0;
ControllerGains.Tv := REAL#0.0;
PressureController.Initialize();
PressureController.Configure(
    Gains := ControllerGains,
    Limits := ControllerLimits,
    SupervisionBand := REAL#0.0,
    Offset := REAL#0.0
);
AlarmLimits.Low := REAL#3.0;
AlarmLimits.High := REAL#10.0;
PressureAlarm.Initialize();
PressureAlarm.SetLimits(Limits := AlarmLimits);
END_METHOD

METHOD PUBLIC Update
VAR_INPUT
    TargetBar : REAL;
END_VAR
PressureValue := Line.PressureBar;
CommandValue := PressureController.Update(Actual := PressureValue, Target := TargetBar);
AlarmValue := PressureAlarm.Update(MeasuredValue := PressureValue);
Line(SpeedPercent := CommandValue);
END_METHOD

PUBLIC PROPERTY PressureBar : REAL
GET
    PressureBar := PressureValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY PumpCommandPercent : REAL
GET
    PumpCommandPercent := CommandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY AlarmActive : BOOL
GET
    AlarmActive := AlarmValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The booster's program: it sets the control up in its first scan and runs it in every scan. *)
PROGRAM Main
VAR
    Control : PumpPressureControl;
    Configured : BOOL;
    TargetBar : REAL := REAL#8.0;
    PressureBar : REAL;
    PumpCommandPercent : REAL;
    AlarmActive : BOOL;
END_VAR

IF NOT Configured THEN
    Control.Initialize();
    Configured := TRUE;
END_IF;
Control.Update(TargetBar := TargetBar);
PressureBar := Control.PressureBar;
PumpCommandPercent := Control.PumpCommandPercent;
AlarmActive := Control.AlarmActive;
END_PROGRAM
