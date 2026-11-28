TEST_PROGRAM TemperatureZoneClassicRepeatsTheThreeBlockPattern
VAR
    ZoneFilter : FT_PT1;
    ZoneController : CTRL_PID;
    ZoneAlarm : HYST;
END_VAR

ZoneFilter(in := REAL#21.0, T := T#1s, K := REAL#1.0);
ZoneController(ACT := ZoneFilter.out, SET_POINT := REAL#23.0, SUP := REAL#0.0, OFS := REAL#0.0, M_I := REAL#45.0, MAN := TRUE, RST := FALSE, KP := REAL#1.0, TN := REAL#1.0, TV := REAL#0.0, LL := REAL#0.0, LH := REAL#100.0);
ZoneAlarm(In := ZoneFilter.out, HIGH_LIMIT := REAL#30.0, LOW_LIMIT := REAL#5.0);

ASSERT_NEAR(EXPECTED := REAL#21.0, ACTUAL := ZoneFilter.out, DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#45.0, ACTUAL := ZoneController.Y, DELTA := REAL#0.001);
ASSERT_FALSE(IN := ZoneAlarm.Q);
END_TEST_PROGRAM

(* Two zones in simulated time, at the task's 100 ms: zone A starts at 21 C with a target of 23 C,
   zone B at 18 C with 22 C. The cabinet settles at 15 C plus 0.15 K per % of heating, so 23 C needs
   (23 - 15) / 0.15 = 53.3 % and 22 C needs 46.7 %; the integral finds them. With the controller's
   KP of 20 % per K and TN of 20 s the zones come up without overshoot and are within 0.1 K after
   120 s, worked out from the cabinet's and the controller's equations apart from the program, and
   no zone alarms. Catches controllers left in manual, a zone that takes the other's target, and
   a loop that does not settle. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM TemperatureZoneClassicZonesSettleAtTheirTargets
VAR
    ZoneA : ClassicZoneControl;
    ZoneB : ClassicZoneControl;
    Cycle : INT;
    AlarmSeen : BOOL;
END_VAR

Cycle := Cycle + 1;
ZoneA(TargetC := REAL#23.0, StartC := REAL#21.0);
ZoneB(TargetC := REAL#22.0, StartC := REAL#18.0);
AlarmSeen := AlarmSeen OR ZoneA.Alarm OR ZoneB.Alarm;
IF Cycle = 1200 THEN
    ASSERT_FALSE(IN := AlarmSeen);
    ASSERT_NEAR(EXPECTED := REAL#23.0, ACTUAL := ZoneA.FilteredC, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#53.3, ACTUAL := ZoneA.HeaterCommand, DELTA := REAL#1.0);
    ASSERT_NEAR(EXPECTED := REAL#22.0, ACTUAL := ZoneB.FilteredC, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#46.7, ACTUAL := ZoneB.HeaterCommand, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
