TEST_PROGRAM TankLevelPidClassicUsesOscatPidDirectly
VAR
    TankController : CTRL_PID;
END_VAR

TankController(
    ACT := REAL#42.0,
    SET_POINT := REAL#75.0,
    SUP := REAL#0.0,
    OFS := REAL#0.0,
    M_I := REAL#35.0,
    MAN := TRUE,
    RST := FALSE,
    KP := REAL#2.0,
    TN := REAL#1.0,
    TV := REAL#0.0,
    LL := REAL#0.0,
    LH := REAL#100.0
);

ASSERT_NEAR(EXPECTED := REAL#35.0, ACTUAL := TankController.Y, DELTA := REAL#0.001);
ASSERT_FALSE(IN := TankController.LIM);
END_TEST_PROGRAM

(* In simulated time, at the task's 100 ms: the tank starts at 42 % with a target of 75 %. The tank
   settles at 1.25 times the valve's opening, so 75 % needs 60 %; the integral finds it. With the
   controller's KP of 2 % per % and TN of 10 s the level rises past the target by less than 1 %
   (to 75.9 %, worked out from the tank's and the controller's equations apart from the program)
   and is at 75 % within 0.1 after 120 s, with the valve at 60 %. Catches a controller left in
   manual, one without its integral, which would settle below the target, and an integral so fast
   that the level overshoots past 77 %. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM TankLevelPidClassicHoldsTheTargetLevel
VAR
    Control : ClassicTankLevelControl;
    Cycle : INT;
    PeakLevel : REAL;
END_VAR

Cycle := Cycle + 1;
Control(TargetLevelPercent := REAL#75.0);
PeakLevel := MAX(PeakLevel, Control.LevelPercent);
IF Cycle = 1200 THEN
    ASSERT_TRUE(IN := PeakLevel < REAL#77.0);
    ASSERT_NEAR(EXPECTED := REAL#75.0, ACTUAL := Control.LevelPercent, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#60.0, ACTUAL := Control.ValveCommandPercent, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
