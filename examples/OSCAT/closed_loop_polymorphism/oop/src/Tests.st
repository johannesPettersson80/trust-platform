TEST_PROGRAM ClosedLoopOopSubstitutePiAndPidBehindOneInterface
VAR
    Loop : IClosedLoopController;
    PiLoop : PiController;
    PidLoop : PidController;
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
PiLoop.SetManual(Manual := TRUE, ManualInput := REAL#42.0);
PidLoop.Initialize();
PidLoop.Configure(Gains := PidGainsValue, Limits := Limits, SupervisionBand := REAL#0.0, Offset := REAL#0.0);
PidLoop.SetManual(Manual := TRUE, ManualInput := REAL#42.0);

Loop := PiLoop;
ASSERT_NEAR(EXPECTED := REAL#42.0, ACTUAL := Loop.Update(Actual := REAL#4.0, Target := REAL#7.0), DELTA := REAL#0.001);
Loop := PidLoop;
ASSERT_NEAR(EXPECTED := REAL#42.0, ACTUAL := Loop.Update(Actual := REAL#4.0, Target := REAL#7.0), DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Polymorphic dispatch sequence test: swap the slot back and forth
   across multiple Update calls. Verifies the interface call dispatches
   to whichever concrete controller is currently assigned, and that
   each controller maintains its own retained state independently. *)
TEST_PROGRAM ClosedLoopOopSwappingControllersDoesNotMixState
VAR
    Loop : IClosedLoopController;
    PiLoop : PiController;
    PidLoop : PidController;
    PiGainsValue : PiGains;
    PidGainsValue : PidGains;
    Limits : RealRange;
    PiOut1 : REAL;
    PidOut1 : REAL;
    PiOut2 : REAL;
    PidOut2 : REAL;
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

(* Drive the PI loop, capture output *)
Loop := PiLoop;
PiOut1 := Loop.Update(Actual := REAL#4.0, Target := REAL#7.0);

(* Switch to PID, drive, capture output *)
Loop := PidLoop;
PidOut1 := Loop.Update(Actual := REAL#4.0, Target := REAL#7.0);

(* Switch back to PI - it must continue from its own retained state,
   not from PidLoop's state *)
Loop := PiLoop;
PiOut2 := Loop.Update(Actual := REAL#4.0, Target := REAL#7.0);

(* And PID retains its own state independently *)
Loop := PidLoop;
PidOut2 := Loop.Update(Actual := REAL#4.0, Target := REAL#7.0);

(* Each controller advanced its integral on its own calls only *)
ASSERT_TRUE(IN := PiOut2 >= PiOut1);
ASSERT_TRUE(IN := PidOut2 >= PidOut1);
END_TEST_PROGRAM

{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClosedLoopOopPiHoldsThePressure
(* In simulated time, at the task's 100 ms, from 4 bar: the PI (KP 1.5, KI 1.0) controller opens the valve, and
   the loop settles at the 7 bar setpoint with the valve at 70 %, where the model's pressure
   settles at 10 * 0.7 = 7 bar. With the loop's gain of 0.1 bar per % and lag of 5 s the closed
   loop is a damped second-order one that settles in about 35 s, so at 120 s the pressure is
   within 0.1 bar. Catches a controller left in manual and one without its integral, which would
   settle far below the setpoint. *)
VAR
    Control : PressureControl;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Control.Initialize();
END_IF;
Control.Update(UsePid := FALSE);
IF Cycle = 1200 THEN
    ASSERT_NEAR(EXPECTED := REAL#7.0, ACTUAL := Control.PressureBar, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#70.0, ACTUAL := Control.ValveCommand, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM


{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClosedLoopOopPidHoldsThePressure
(* In simulated time, at the task's 100 ms, from 4 bar: the PID (KP 1.5, TN 1 s, TV 0.2 s) controller opens the valve, and
   the loop settles at the 7 bar setpoint with the valve at 70 %, where the model's pressure
   settles at 10 * 0.7 = 7 bar. With the loop's gain of 0.1 bar per % and lag of 5 s the closed
   loop is a damped second-order one that settles in about 35 s, so at 120 s the pressure is
   within 0.1 bar. Catches a controller left in manual and one without its integral, which would
   settle far below the setpoint. *)
VAR
    Control : PressureControl;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Control.Initialize();
END_IF;
Control.Update(UsePid := TRUE);
IF Cycle = 1200 THEN
    ASSERT_NEAR(EXPECTED := REAL#7.0, ACTUAL := Control.PressureBar, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#70.0, ACTUAL := Control.ValveCommand, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
