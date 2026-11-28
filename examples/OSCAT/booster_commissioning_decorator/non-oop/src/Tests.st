TEST_PROGRAM ClassicCommissioningUsesInlineBranches
(* In commissioning mode the pressure is the simulated sine around 4.5 bar, so the command is 0 or
   50 % depending on its phase; in loopback the real pump never runs. *)
VAR
    Cell : ClassicCommissioningBooster;
    Speed : REAL;
END_VAR

Cell.Initialize();
Speed := Cell.Update(RealPressureBar := REAL#9.0, CommissioningMode := TRUE, LoopbackOnly := TRUE, PressureSetpoint := REAL#4.5);
ASSERT_FALSE(IN := Cell.RealPumpRunning);
ASSERT_TRUE(IN := (Speed = REAL#0.0) OR (Speed = REAL#50.0));
END_TEST_PROGRAM

TEST_PROGRAM ClassicLoopbackStopsARunningRealPump
(* Live: 3.0 bar below the 4.5 bar setpoint runs the real pump at 50 %; loopback then holds it
   stopped though the command stays 50 %; 9.0 bar stops the command. *)
VAR
    Cell : ClassicCommissioningBooster;
    Speed : REAL;
END_VAR

Cell.Initialize();
Speed := Cell.Update(RealPressureBar := REAL#3.0, CommissioningMode := FALSE, LoopbackOnly := FALSE, PressureSetpoint := REAL#4.5);
ASSERT_EQUAL(EXPECTED := REAL#50.0, ACTUAL := Speed);
ASSERT_TRUE(IN := Cell.RealPumpRunning);
Speed := Cell.Update(RealPressureBar := REAL#3.0, CommissioningMode := FALSE, LoopbackOnly := TRUE, PressureSetpoint := REAL#4.5);
ASSERT_EQUAL(EXPECTED := REAL#50.0, ACTUAL := Speed);
ASSERT_FALSE(IN := Cell.RealPumpRunning);
Speed := Cell.Update(RealPressureBar := REAL#9.0, CommissioningMode := FALSE, LoopbackOnly := FALSE, PressureSetpoint := REAL#4.5);
ASSERT_EQUAL(EXPECTED := REAL#0.0, ACTUAL := Speed);
ASSERT_FALSE(IN := Cell.RealPumpRunning);
END_TEST_PROGRAM
