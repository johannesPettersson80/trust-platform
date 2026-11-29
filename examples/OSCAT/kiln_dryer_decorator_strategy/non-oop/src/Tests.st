(* In simulated time, at the task's 100 ms: softwood at 20 % moisture, a step to 30 % in cycle 11,
   and one bad reading of 150 % in cycle 60. FT_PT1 gives 20 % on its first call, so the heat is
   (20 - 12) * 3 = 24 %. From the step it moves a tenth of the way per scan: 30 - 10 * 0.9^10 =
   26.51 % in cycle 20, heat 43.54 %, and 30 - 10 * 0.9^49 = 29.94 % in cycle 59, heat 53.83 %.
   The bad reading in cycle 60 keeps that value, so the heat stays at 53.83 % with the quality 0,
   and the next reading is good again. Catches a dryer without its filter, and one that heats on
   a bad reading, which here would be 100 %. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicKilnDryerFiltersAndHoldsABadReading
VAR
    Dryer : ClassicKilnDryer;
    Cycle : INT;
    Raw : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle < 11 THEN
    Raw := REAL#20.0;
ELSIF Cycle = 60 THEN
    Raw := REAL#150.0;
ELSE
    Raw := REAL#30.0;
END_IF;
Dryer(ProductId := INT#1, RawMoisturePct := Raw);
IF Cycle = 1 THEN
    ASSERT_NEAR(EXPECTED := REAL#24.0, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.001);
ELSIF Cycle = 20 THEN
    ASSERT_NEAR(EXPECTED := REAL#26.51, ACTUAL := Dryer.Moisture, DELTA := REAL#0.01);
    ASSERT_NEAR(EXPECTED := REAL#43.54, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.02);
ELSIF Cycle = 60 THEN
    ASSERT_NEAR(EXPECTED := REAL#53.83, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.02);
    ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := Dryer.MoistureQuality);
ELSIF Cycle = 61 THEN
    ASSERT_EQUAL(EXPECTED := BYTE#2, ACTUAL := Dryer.MoistureQuality);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* At 30 % moisture hardwood heats (30 - 8) * 2 = 44 % with the fans at 30 %, and softwood
   (30 - 12) * 3 = 54 % with the fans at 45 %; the profile follows the product from one call to
   the next. Catches the wrong profile's numbers. *)
TEST_PROGRAM ClassicKilnDryerSwitchesProfileWithTheProduct
VAR
    Dryer : ClassicKilnDryer;
END_VAR

Dryer(ProductId := INT#2, RawMoisturePct := REAL#30.0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Dryer.ActiveProfileId);
ASSERT_NEAR(EXPECTED := REAL#44.0, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#30.0, ACTUAL := Dryer.FanSpeed, DELTA := REAL#0.001);
Dryer(ProductId := INT#1, RawMoisturePct := REAL#30.0);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Dryer.ActiveProfileId);
ASSERT_NEAR(EXPECTED := REAL#54.0, ACTUAL := Dryer.HeatCommand, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#45.0, ACTUAL := Dryer.FanSpeed, DELTA := REAL#0.001);
END_TEST_PROGRAM
