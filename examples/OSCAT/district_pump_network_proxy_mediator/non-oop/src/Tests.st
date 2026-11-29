(* In simulated time, at the task's 100 ms: the local demand is 20 m³/h, north's 15 and east's 10, all
   fresh, so the total is 45 m³/h and the pump runs at 90 %. North's link fails in cycle 100: its
   quality is bad and its value reads 0, but the station keeps north's 15 m³/h, so the speed stays
   at 90 % and one remote counts as stale. North is back in cycle 200 with 18 m³/h: 48 m³/h, 96 %.
   East's messages stop after cycle 150 while its last value stays: its age reaches 30 s in cycle
   450, still fresh, and 31 s in cycle 460, stale, and its 10 m³/h still counts. Catches a station
   that drops a stale district to 0, here to 60 %, and a stale alarm that misses the age. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicDistrictHoldsAStaleDemand
VAR
    Network : ClassicDistrictPumpNetwork;
    Cycle : INT;
    NorthDemand : REAL;
    EastAge : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle < 100 THEN
    NorthDemand := REAL#15.0;
ELSIF Cycle < 200 THEN
    NorthDemand := REAL#0.0;
ELSE
    NorthDemand := REAL#18.0;
END_IF;
IF Cycle > 150 THEN
    EastAge := (Cycle - INT#150) / INT#10;
END_IF;
Network(LocalDemandM3H := REAL#20.0, NorthDemandM3H := NorthDemand, NorthQualityGood := Cycle < 100 OR Cycle >= 200,
        NorthAgeSeconds := INT#0, EastDemandM3H := REAL#10.0, EastQualityGood := TRUE, EastAgeSeconds := EastAge,
        SuctionHealthy := TRUE);
IF Cycle = 99 THEN
    ASSERT_NEAR(EXPECTED := REAL#90.0, ACTUAL := Network.PumpSpeedPct, DELTA := REAL#0.001);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Network.RemoteStaleCount);
ELSIF Cycle = 100 THEN
    ASSERT_NEAR(EXPECTED := REAL#45.0, ACTUAL := Network.TotalDemandM3H, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#90.0, ACTUAL := Network.PumpSpeedPct, DELTA := REAL#0.001);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Network.RemoteStaleCount);
ELSIF Cycle = 200 THEN
    ASSERT_NEAR(EXPECTED := REAL#96.0, ACTUAL := Network.PumpSpeedPct, DELTA := REAL#0.001);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Network.RemoteStaleCount);
ELSIF Cycle = 450 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Network.RemoteStaleCount);
ELSIF Cycle = 460 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Network.RemoteStaleCount);
    ASSERT_NEAR(EXPECTED := REAL#48.0, ACTUAL := Network.TotalDemandM3H, DELTA := REAL#0.001);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Without suction pressure the pump stops whatever the demand, and the class A alarm is on; with
   it the speed is 2 % per m³/h, 90 % for 45 m³/h. Catches a pump that runs dry. *)
TEST_PROGRAM ClassicDistrictStopsWithoutSuction
VAR
    Network : ClassicDistrictPumpNetwork;
END_VAR

Network(LocalDemandM3H := REAL#20.0, NorthDemandM3H := REAL#15.0, NorthQualityGood := TRUE, NorthAgeSeconds := INT#5,
        EastDemandM3H := REAL#10.0, EastQualityGood := TRUE, EastAgeSeconds := INT#5, SuctionHealthy := FALSE);
ASSERT_TRUE(IN := Network.ClassAAlarm);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Network.PumpSpeedPct, DELTA := REAL#0.001);
Network(LocalDemandM3H := REAL#20.0, NorthDemandM3H := REAL#15.0, NorthQualityGood := TRUE, NorthAgeSeconds := INT#5,
        EastDemandM3H := REAL#10.0, EastQualityGood := TRUE, EastAgeSeconds := INT#5, SuctionHealthy := TRUE);
ASSERT_FALSE(IN := Network.ClassAAlarm);
ASSERT_NEAR(EXPECTED := REAL#90.0, ACTUAL := Network.PumpSpeedPct, DELTA := REAL#0.001);
END_TEST_PROGRAM
