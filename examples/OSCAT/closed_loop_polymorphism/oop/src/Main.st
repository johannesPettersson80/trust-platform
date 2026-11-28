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

FUNCTION_BLOCK PressureControl
(* The pressure control, composed of the OSCAT OOP library's PiController and PidController: the one
   chosen by UsePid, held as an IClosedLoopController, drives the valve to hold 7 bar. *)
VAR
    PiLoop : PiController;
    PidLoop : PidController;
    Line : PressureLoopModel;
    Loop : IClosedLoopController;
    PressureBarValue : REAL;
    ValveCommandValue : REAL;
    CommandLimitedValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
VAR
    PiGainsValue : PiGains;
    PidGainsValue : PidGains;
    Limits : RealRange;
END_VAR
Limits.Low := REAL#0.0;
Limits.High := REAL#100.0;
PiGainsValue.Kp := REAL#1.5;
PiGainsValue.Ki := REAL#1.0;
PidGainsValue.Kp := REAL#1.5;
PidGainsValue.Tn := REAL#1.0;
PidGainsValue.Tv := REAL#0.2;
PiLoop.Initialize();
PiLoop.Configure(Gains := PiGainsValue, Limits := Limits, SupervisionBand := REAL#0.0, Offset := REAL#0.0);
PidLoop.Initialize();
PidLoop.Configure(Gains := PidGainsValue, Limits := Limits, SupervisionBand := REAL#0.0, Offset := REAL#0.0);
END_METHOD

METHOD PUBLIC Update
VAR_INPUT
    UsePid : BOOL;
END_VAR
IF UsePid THEN
    Loop := PidLoop;
ELSE
    Loop := PiLoop;
END_IF;
PressureBarValue := Line.PressureBar;
ValveCommandValue := Loop.Update(Actual := PressureBarValue, Target := REAL#7.0);
CommandLimitedValue := Loop.Limited;
Line(ValvePercent := ValveCommandValue);
END_METHOD

PUBLIC PROPERTY PressureBar : REAL
GET
    PressureBar := PressureBarValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ValveCommand : REAL
GET
    ValveCommand := ValveCommandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY CommandLimited : BOOL
GET
    CommandLimited := CommandLimitedValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Main sets the pressure control up once and runs it every scan. *)
PROGRAM Main
VAR
    UsePid : BOOL := FALSE;
    Control : PressureControl;
    Initialized : BOOL;
END_VAR

IF NOT Initialized THEN
    Control.Initialize();
    Initialized := TRUE;
END_IF;
Control.Update(UsePid := UsePid);
END_PROGRAM
