TEST_PROGRAM PumpPressureClassicControlsAndRaisesAlarm
VAR
    PressureController : CTRL_PID;
    PressureAlarm : HYST;
END_VAR

PressureController(
    ACT := REAL#12.0,
    SET_POINT := REAL#8.0,
    SUP := REAL#0.0,
    OFS := REAL#0.0,
    M_I := REAL#60.0,
    MAN := TRUE,
    RST := FALSE,
    KP := REAL#1.5,
    TN := REAL#1.0,
    TV := REAL#0.0,
    LL := REAL#0.0,
    LH := REAL#100.0
);
PressureAlarm(In := REAL#12.0, HIGH_LIMIT := REAL#10.0, LOW_LIMIT := REAL#3.0);

ASSERT_NEAR(EXPECTED := REAL#60.0, ACTUAL := PressureController.Y, DELTA := REAL#0.001);
ASSERT_TRUE(IN := PressureAlarm.Q);
END_TEST_PROGRAM

(* In simulated time, at the task's 100 ms, from 0 bar: the controller (KP 1.5 % per bar, TN 1 s)
   speeds the pump up, and the loop settles at the 8 bar setpoint with the pump at 66.7 %, where
   the model's pressure settles at 12 * 0.667 = 8 bar. With the loop's gain of 0.12 bar per % and
   lag of 2 s the closed loop has no overshoot and settles in about 30 s, so at 60 s the pressure is
   within 0.1 bar, and the high-pressure alarm never trips on the way up. Catches a controller left
   in manual, one without its integral, which would settle below the setpoint, and an overshoot
   into the alarm. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM PumpPressureClassicHoldsTheSetpoint
VAR
    Control : ClassicPumpPressureControl;
    Cycle : INT;
    AlarmSeen : BOOL;
END_VAR

Cycle := Cycle + 1;
Control(TargetBar := REAL#8.0);
AlarmSeen := AlarmSeen OR Control.AlarmActive;
IF Cycle = 600 THEN
    ASSERT_FALSE(IN := AlarmSeen);
    ASSERT_NEAR(EXPECTED := REAL#8.0, ACTUAL := Control.PressureBar, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#66.7, ACTUAL := Control.PumpCommandPercent, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
