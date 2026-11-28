(* Summer water at 32 C is above 26 + 5 C, so the fan runs at stage 2; winter water at 20 C is
   below its 32 C threshold, and 0 C outdoors and 2,000 uS/cm arm the basin heater and open the
   bleed. Catches the winter thresholds applied in summer and the reverse. *)
TEST_PROGRAM ClassicCoolingTowerBranchesOnSeason
VAR
    Tower : ClassicCoolingTower;
END_VAR

Tower(SeasonRequest := INT#1, WaterTempC := REAL#32.0, OutdoorTempC := REAL#20.0, ConductivityUs := REAL#1000.0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Tower.FanStage);
ASSERT_FALSE(IN := Tower.BasinHeater);
Tower(SeasonRequest := INT#2, WaterTempC := REAL#20.0, OutdoorTempC := REAL#0.0, ConductivityUs := REAL#2000.0);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Tower.FanStage);
ASSERT_TRUE(IN := Tower.BasinHeater);
ASSERT_TRUE(IN := Tower.BleedValve);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Tower.SeasonId);
END_TEST_PROGRAM

(* In simulated time, at 100 ms a cycle: summer water at 32 C runs the fan from the first cycle to
   the 30th, 20 C stops it from cycle 31 to 40, and 28 C runs it at stage 1 from cycle 41. ONTIME
   adds, in each cycle the fan runs, the time since its call before, and nothing in the first: 2.9 s
   by cycle 30, so 2 whole seconds, the same while the fan is stopped, and 3 from cycle 41, whose
   100 ms complete the third second. The fan has started twice. Catches a meter that counts while
   the fan is stopped, one that loses the part second when the fan stops, and a start counted in
   every cycle. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicCoolingTowerCountsTheFanRunTime
VAR
    Tower : ClassicCoolingTower;
    Cycle : INT;
    WaterTempC : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle <= 30 THEN
    WaterTempC := REAL#32.0;
ELSIF Cycle <= 40 THEN
    WaterTempC := REAL#20.0;
ELSE
    WaterTempC := REAL#28.0;
END_IF;
Tower(SeasonRequest := INT#1, WaterTempC := WaterTempC, OutdoorTempC := REAL#20.0, ConductivityUs := REAL#1000.0);
IF Cycle = 30 THEN
    ASSERT_EQUAL(EXPECTED := UDINT#2, ACTUAL := Tower.FanRunSeconds);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Tower.FanStarts);
ELSIF Cycle = 40 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Tower.FanStage);
    ASSERT_EQUAL(EXPECTED := UDINT#2, ACTUAL := Tower.FanRunSeconds);
ELSIF Cycle = 41 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Tower.FanStage);
    ASSERT_EQUAL(EXPECTED := UDINT#3, ACTUAL := Tower.FanRunSeconds);
    ASSERT_EQUAL(EXPECTED := UDINT#2, ACTUAL := Tower.FanStarts);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
