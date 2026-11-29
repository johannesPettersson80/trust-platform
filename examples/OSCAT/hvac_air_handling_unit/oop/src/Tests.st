(* In simulated time, at the task's 100 ms, with an air handling unit that the test plays: the supply
   air settles towards the outdoor temperature plus 0.3 K for each percent of the heating valve, with a
   time constant of 10 s. Outdoors it is 0 °C, and the scheduled setpoint is 21 °C. In comfort the PI
   controller, KP 5 %/K and integral time 10 s, holds the supply at 21.0 °C by cycle 600, the valve at
   the 70.0 % that the coil needs, 21 K / 0.3 K per %. In economy from cycle 601 the setpoint drops by
   4 K, and in that scan only the proportional part moves, by 5 x -4 K, to 49.9 %; by cycle 1200 the
   supply holds 17.0 °C with the valve at 56.7 %. Worked out by hand from the plant's steady state.
   Catches proportional control alone, which this example used with a deadband and which leaves the
   supply 8.4 K short at this gain, and a controller of its own for each mode, which starts from
   nothing when the mode changes. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM AhuHoldsTheSupplyTemperatureInBothModes
VAR
    Ahu : AhuController;
    Cycle : INT;
    SupplyTemp : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Ahu.Initialize();
END_IF;
SupplyTemp := SupplyTemp + (REAL#0.3 * Ahu.HeatingCommand - SupplyTemp) * REAL#0.01;
Ahu.Update(ModeRequest := SEL(Cycle > 600, INT#2, INT#1), OutdoorTemp := REAL#0.0, SupplyTemp := SupplyTemp, SupplySetpoint := REAL#21.0,
           SmokeClear := TRUE, FreezeStatClear := TRUE, SupplyFanHealthy := TRUE);
IF Cycle = 600 THEN
    ASSERT_NEAR(EXPECTED := REAL#21.0, ACTUAL := SupplyTemp, DELTA := REAL#0.05);
    ASSERT_NEAR(EXPECTED := REAL#70.0, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.1);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Ahu.ActiveMode);
    ASSERT_TRUE(IN := Ahu.FanEnable);
    ASSERT_TRUE(IN := Ahu.OutdoorDamperOpen);
ELSIF Cycle = 601 THEN
    ASSERT_NEAR(EXPECTED := REAL#49.9, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.05);
ELSIF Cycle = 1200 THEN
    ASSERT_NEAR(EXPECTED := REAL#17.0, ACTUAL := SupplyTemp, DELTA := REAL#0.05);
    ASSERT_NEAR(EXPECTED := REAL#56.67, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.1);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Ahu.ActiveMode);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* In simulated time, at the task's 100 ms, in comfort with the supply at 20 °C. The freeze stat trips
   in cycle 10: the fan stops, the outdoor air damper closes, the heating valve opens fully, and the
   alarm is 16#A102. The stat is clear again from cycle 20, but the shutdown holds until the reset in
   cycle 30, when the controller starts afresh: 5 %/K x 1 K and 0.05 % of integral, 5.05 %, and 5.5 %
   nine scans later. Smoke from cycle 40 stops the fan with the valve shut, 16#A100; the freeze stat trips
   again in cycles 45 to 47 and opens the valve fully even so. A reset in cycle 50, with the smoke
   still there, clears only the frost alarm; the one in cycle 61, after the smoke has gone, restarts
   the fan. A fan fault in cycles 70 to 74 stops it, 16#A101, until a reset. Worked out by hand.
   Catches a fan that blows on through a tripped freeze stat, as this example's did, alarms that hold
   for ever or not at all, as its two versions did, a smoke shutdown that keeps the valve shut while
   the coil freezes, a controller that stays where it was before the shutdown, and a reset that
   clears an alarm whose cause is still there. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM AhuShutsDownAndHoldsItsAlarms
VAR
    Ahu : AhuController;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Ahu.Initialize();
END_IF;
Ahu.Update(ModeRequest := INT#2, OutdoorTemp := REAL#0.0, SupplyTemp := REAL#20.0, SupplySetpoint := REAL#21.0,
           SmokeClear := (Cycle < 40) OR (Cycle >= 60), FreezeStatClear := NOT (((Cycle >= 10) AND (Cycle < 20)) OR ((Cycle >= 45) AND (Cycle < 48))),
           SupplyFanHealthy := (Cycle < 70) OR (Cycle >= 75), AlarmReset := (Cycle = 30) OR (Cycle = 50) OR (Cycle = 61));
IF Cycle = 5 THEN
    ASSERT_TRUE(IN := Ahu.FanEnable);
    ASSERT_FALSE(IN := Ahu.AlarmActive);
ELSIF Cycle = 10 THEN
    ASSERT_FALSE(IN := Ahu.FanEnable);
    ASSERT_FALSE(IN := Ahu.OutdoorDamperOpen);
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.001);
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Ahu.ActiveMode);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A102, ACTUAL := Ahu.AlarmCode);
ELSIF Cycle = 25 THEN
    ASSERT_FALSE(IN := Ahu.FanEnable);
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.001);
ELSIF Cycle = 30 THEN
    ASSERT_TRUE(IN := Ahu.FanEnable);
    ASSERT_TRUE(IN := Ahu.OutdoorDamperOpen);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Ahu.ActiveMode);
    ASSERT_EQUAL(EXPECTED := DWORD#0, ACTUAL := Ahu.AlarmCode);
    ASSERT_NEAR(EXPECTED := REAL#5.05, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.001);
ELSIF Cycle = 39 THEN
    ASSERT_NEAR(EXPECTED := REAL#5.5, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.001);
ELSIF Cycle = 40 THEN
    ASSERT_FALSE(IN := Ahu.FanEnable);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.001);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A100, ACTUAL := Ahu.AlarmCode);
ELSIF Cycle = 45 THEN
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.001);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A100, ACTUAL := Ahu.AlarmCode);
ELSIF Cycle = 50 THEN
    ASSERT_FALSE(IN := Ahu.FanEnable);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Ahu.HeatingCommand, DELTA := REAL#0.001);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A100, ACTUAL := Ahu.AlarmCode);
ELSIF Cycle = 61 THEN
    ASSERT_TRUE(IN := Ahu.FanEnable);
    ASSERT_FALSE(IN := Ahu.AlarmActive);
ELSIF Cycle = 70 THEN
    ASSERT_FALSE(IN := Ahu.FanEnable);
    ASSERT_EQUAL(EXPECTED := DWORD#16#A101, ACTUAL := Ahu.AlarmCode);
ELSIF Cycle = 75 THEN
    ASSERT_FALSE(IN := Ahu.FanEnable);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Ten scans at the task's 100 ms with the supply at 30 °C, above its 21 °C setpoint, so the controller
   would shut the valve: at -10 °C outdoors the valve stays at 20.0 %, at 0 °C it shuts, 0.0 %. Catches
   a heating valve that closes while freezing air crosses the coil. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM AhuKeepsTheValveOpenInFrost
VAR
    Cold : AhuController;
    Mild : AhuController;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Cold.Initialize();
    Mild.Initialize();
END_IF;
Cold.Update(ModeRequest := INT#2, OutdoorTemp := REAL#-10.0, SupplyTemp := REAL#30.0, SupplySetpoint := REAL#21.0, SmokeClear := TRUE,
            FreezeStatClear := TRUE, SupplyFanHealthy := TRUE);
Mild.Update(ModeRequest := INT#2, OutdoorTemp := REAL#0.0, SupplyTemp := REAL#30.0, SupplySetpoint := REAL#21.0, SmokeClear := TRUE,
            FreezeStatClear := TRUE, SupplyFanHealthy := TRUE);
IF Cycle = 10 THEN
    ASSERT_NEAR(EXPECTED := REAL#20.0, ACTUAL := Cold.HeatingCommand, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Mild.HeatingCommand, DELTA := REAL#0.001);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
