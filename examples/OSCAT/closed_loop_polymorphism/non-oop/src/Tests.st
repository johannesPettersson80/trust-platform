TEST_PROGRAM ClosedLoopClassicBranchesBetweenPiAndPid
VAR
    PiLoop : CTRL_PI;
    PidLoop : CTRL_PID;
END_VAR

PiLoop(
    ACT := REAL#4.0,
    SET_POINT := REAL#7.0,
    SUP := REAL#0.0,
    OFS := REAL#0.0,
    M_I := REAL#42.0,
    MAN := TRUE,
    RST := FALSE,
    KP := REAL#1.5,
    KI := REAL#1.0,
    LL := REAL#0.0,
    LH := REAL#100.0
);
PidLoop(
    ACT := REAL#4.0,
    SET_POINT := REAL#7.0,
    SUP := REAL#0.0,
    OFS := REAL#0.0,
    M_I := REAL#42.0,
    MAN := TRUE,
    RST := FALSE,
    KP := REAL#1.5,
    TN := REAL#1.0,
    TV := REAL#0.2,
    LL := REAL#0.0,
    LH := REAL#100.0
);

ASSERT_NEAR(EXPECTED := REAL#42.0, ACTUAL := PiLoop.Y, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#42.0, ACTUAL := PidLoop.Y, DELTA := REAL#0.001);
END_TEST_PROGRAM

{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClosedLoopClassicPiHoldsThePressure
(* In simulated time, at the task's 100 ms, from 4 bar: the PI (KP 1.5, KI 1.0) controller opens the valve, and
   the loop settles at the 7 bar setpoint with the valve at 70 %, where the model's pressure
   settles at 10 * 0.7 = 7 bar. With the loop's gain of 0.1 bar per % and lag of 5 s the closed
   loop is a damped second-order one that settles in about 35 s, so at 120 s the pressure is
   within 0.1 bar. Catches a controller left in manual and one without its integral, which would
   settle far below the setpoint. *)
VAR
    Control : ClassicPressureControl;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Control(UsePid := FALSE);
IF Cycle = 1200 THEN
    ASSERT_NEAR(EXPECTED := REAL#7.0, ACTUAL := Control.PressureBar, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#70.0, ACTUAL := Control.ValveCommand, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM


{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClosedLoopClassicPidHoldsThePressure
(* In simulated time, at the task's 100 ms, from 4 bar: the PID (KP 1.5, TN 1 s, TV 0.2 s) controller opens the valve, and
   the loop settles at the 7 bar setpoint with the valve at 70 %, where the model's pressure
   settles at 10 * 0.7 = 7 bar. With the loop's gain of 0.1 bar per % and lag of 5 s the closed
   loop is a damped second-order one that settles in about 35 s, so at 120 s the pressure is
   within 0.1 bar. Catches a controller left in manual and one without its integral, which would
   settle far below the setpoint. *)
VAR
    Control : ClassicPressureControl;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Control(UsePid := TRUE);
IF Cycle = 1200 THEN
    ASSERT_NEAR(EXPECTED := REAL#7.0, ACTUAL := Control.PressureBar, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#70.0, ACTUAL := Control.ValveCommand, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
