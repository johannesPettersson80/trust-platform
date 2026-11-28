(* 10 m/s is above the alarm's 8 m/s and is force 5: (10 * 1.196172)^(2/3) = 5.23, rounded. The test
   used to compare MS_TO_BFT with itself. Catches a wrong Beaufort factor and an alarm limit read
   the wrong way round. *)
TEST_PROGRAM WindSpeedAlarmClassicConvertsAndRaisesAlarm
VAR
    WindAlarm : HYST;
END_VAR

WindAlarm(In := REAL#10.0, HIGH_LIMIT := REAL#8.0, LOW_LIMIT := REAL#3.0);
ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := MS_TO_BFT(MS := REAL#10.0));
ASSERT_TRUE(IN := WindAlarm.Q);
END_TEST_PROGRAM

(* A gust in simulated time, at the task's 100 ms: the wind blows 2 m/s for 1 s, gusts to 10 m/s for
   1 s from cycle 11, drops to 5 m/s for 2 s from cycle 21 and to 2 m/s from cycle 41. The alarm is
   off in the calm, on from cycle 11, still on at 5 m/s in cycle 40, inside the 3 to 8 m/s band, and
   off from cycle 41. The forces are (v * 1.196172)^(2/3), rounded: 2 m/s is 1.79, force 2; 10 m/s
   is 5.23, force 5; 5 m/s is 3.29, force 3. Catches an alarm without its band, which would clear
   at 5 m/s, and a Beaufort force that is not rounded. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM WindSpeedAlarmClassicHoldsThroughTheGust
VAR
    WindAlarm : HYST;
    Cycle : INT;
    Wind : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle <= 10 THEN
    Wind := REAL#2.0;
ELSIF Cycle <= 20 THEN
    Wind := REAL#10.0;
ELSIF Cycle <= 40 THEN
    Wind := REAL#5.0;
ELSE
    Wind := REAL#2.0;
END_IF;
WindAlarm(In := Wind, HIGH_LIMIT := REAL#8.0, LOW_LIMIT := REAL#3.0);
IF Cycle = 10 THEN
    ASSERT_FALSE(IN := WindAlarm.Q);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := MS_TO_BFT(MS := Wind));
ELSIF Cycle = 11 THEN
    ASSERT_TRUE(IN := WindAlarm.Q);
    ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := MS_TO_BFT(MS := Wind));
ELSIF Cycle = 40 THEN
    ASSERT_TRUE(IN := WindAlarm.Q);
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := MS_TO_BFT(MS := Wind));
ELSIF Cycle = 41 THEN
    ASSERT_FALSE(IN := WindAlarm.Q);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
