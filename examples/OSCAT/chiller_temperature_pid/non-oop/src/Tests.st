TEST_PROGRAM ChillerTemperaturePidClassicConvertsAndControls
VAR
    TemperatureConversion : TEMPERATURE;
    ChillerController : CTRL_PID;
END_VAR

TemperatureConversion(C := REAL#12.0);
ChillerController(
    ACT := REAL#12.0,
    SET_POINT := REAL#7.0,
    SUP := REAL#0.0,
    OFS := REAL#0.0,
    M_I := REAL#45.0,
    MAN := TRUE,
    RST := FALSE,
    KP := REAL#2.0,
    TN := REAL#1.0,
    TV := REAL#0.0,
    LL := REAL#0.0,
    LH := REAL#100.0
);

ASSERT_NEAR(EXPECTED := REAL#285.15, ACTUAL := TemperatureConversion.YK, DELTA := REAL#0.01);
ASSERT_NEAR(EXPECTED := REAL#45.0, ACTUAL := ChillerController.Y, DELTA := REAL#0.001);
END_TEST_PROGRAM

{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ChillerClassicHoldsTheReturnTemperatureAtItsSetpoint
(* In simulated time, at the task's 100 ms, from 12 °C: the reverse-acting PI controller (KP -8,
   TN 20 s) opens the valve, and the loop settles at the 7 °C setpoint with the valve at 70 %, where
   the model's water settles at 14 - 10 * 0.7 = 7 °C. With TN equal to the loop's 20 s lag, the
   closed loop is a first-order lag of 20 / (8 * 0.1) = 25 s, so at 120 s the start error of 5 K is
   down to about 0.04 K. Catches a controller that acts the wrong way (the water warms towards
   14 °C) and one left in manual (the valve stays where it is). *)
VAR
    Chiller : ChillerTemperatureControl;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Chiller();
IF Cycle = 1200 THEN
    ASSERT_NEAR(EXPECTED := REAL#7.0, ACTUAL := Chiller.ReturnTemperatureCelsius, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#70.0, ACTUAL := Chiller.ValveCommandPercent, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
