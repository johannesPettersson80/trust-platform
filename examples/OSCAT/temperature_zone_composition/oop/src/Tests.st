(* One zone's first two scans in simulated time, at 100 ms: the cabinet starts at 21 C and its first
   step, with no heat yet, takes it to 21 + (15 - 21) * 0.1 / 20 = 20.97 C, which the filter returns
   as its first reading. OSCAT's controller only sets its integrator up on its first call and gives
   0 %. In the second scan the cabinet is at 20.94 C and the filter at 20.967 C, an error of 2.033 K,
   and the controller gives KP times the error plus KP / TN times its integral:
   20 * (2.033 + 2.031 * 0.1 / 20) = 40.86 %. Nothing alarms. Catches a zone that starts from 0 C,
   which would alarm for frost at once, and a wrong gain. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM TemperatureZoneComponentComposesFilterControllerAndAlarm
VAR
    Zone : TemperatureZoneController;
    Cycle : INT;
    Command : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Zone.Initialize(StartC := REAL#21.0);
END_IF;
Command := Zone.Update(TargetTemperature := REAL#23.0);
IF Cycle = 1 THEN
    ASSERT_NEAR(EXPECTED := REAL#20.97, ACTUAL := Zone.FilteredTemperature, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Command, DELTA := REAL#0.001);
    ASSERT_FALSE(IN := Zone.Alarm);
ELSE
    ASSERT_NEAR(EXPECTED := REAL#40.86, ACTUAL := Command, DELTA := REAL#0.01);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Two zones in simulated time, at the task's 100 ms: zone A starts at 21 C with a target of 23 C,
   zone B at 18 C with 22 C. The cabinet settles at 15 C plus 0.15 K per % of heating, so 23 C needs
   (23 - 15) / 0.15 = 53.3 % and 22 C needs 46.7 %; the integral finds them. With the controller's
   KP of 20 % per K and TN of 20 s the zones come up without overshoot and are within 0.1 K after
   120 s, worked out from the cabinet's and the controller's equations apart from the program, and
   no zone alarms. Catches controllers left in manual, a zone that takes the other's target, and
   a loop that does not settle. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM TemperatureZoneZonesSettleAtTheirTargets
VAR
    ZoneA : TemperatureZoneController;
    ZoneB : TemperatureZoneController;
    Cycle : INT;
    AlarmSeen : BOOL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    ZoneA.Initialize(StartC := REAL#21.0);
    ZoneB.Initialize(StartC := REAL#18.0);
END_IF;
ZoneA.Update(TargetTemperature := REAL#23.0);
ZoneB.Update(TargetTemperature := REAL#22.0);
AlarmSeen := AlarmSeen OR ZoneA.Alarm OR ZoneB.Alarm;
IF Cycle = 1200 THEN
    ASSERT_FALSE(IN := AlarmSeen);
    ASSERT_NEAR(EXPECTED := REAL#23.0, ACTUAL := ZoneA.FilteredTemperature, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#53.3, ACTUAL := ZoneA.Command, DELTA := REAL#1.0);
    ASSERT_NEAR(EXPECTED := REAL#22.0, ACTUAL := ZoneB.FilteredTemperature, DELTA := REAL#0.1);
    ASSERT_NEAR(EXPECTED := REAL#46.7, ACTUAL := ZoneB.Command, DELTA := REAL#1.0);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A cold start: a zone at 3 C is below the 5 C frost limit and alarms; the controller heats at full
   power, the cabinet rises towards 30 C with its lag of 20 s and passes 5 C after about 1.5 s, and
   with the filter's 1 s the alarm is gone by cycle 50, 4.9 s. Catches an alarm that watches only
   overheating. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM TemperatureZoneAlarmsForFrostAtAColdStart
VAR
    Zone : TemperatureZoneController;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Zone.Initialize(StartC := REAL#3.0);
END_IF;
Zone.Update(TargetTemperature := REAL#22.0);
IF Cycle = 1 THEN
    ASSERT_TRUE(IN := Zone.Alarm);
ELSIF Cycle = 50 THEN
    ASSERT_FALSE(IN := Zone.Alarm);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Two zones keep their own cabinet, filter and controller, in simulated time at 100 ms: started at
   21 C and 3 C with targets of 23 C and 22 C, their first readings are 20.97 C and
   3 + (15 - 3) * 0.1 / 20 = 3.06 C and only the cold one alarms; in the second scan the cold one
   heats at the 100 % limit and the other at 40.86 %. Catches state shared between the zones. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM TemperatureZoneTwoInstancesAreIndependent
VAR
    ZoneA : TemperatureZoneController;
    ZoneB : TemperatureZoneController;
    Cycle : INT;
    ZoneACommand : REAL;
    ZoneBCommand : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    ZoneA.Initialize(StartC := REAL#21.0);
    ZoneB.Initialize(StartC := REAL#3.0);
END_IF;
ZoneACommand := ZoneA.Update(TargetTemperature := REAL#23.0);
ZoneBCommand := ZoneB.Update(TargetTemperature := REAL#22.0);
IF Cycle = 1 THEN
    ASSERT_NEAR(EXPECTED := REAL#20.97, ACTUAL := ZoneA.FilteredTemperature, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#3.06, ACTUAL := ZoneB.FilteredTemperature, DELTA := REAL#0.001);
    ASSERT_FALSE(IN := ZoneA.Alarm);
    ASSERT_TRUE(IN := ZoneB.Alarm);
ELSE
    ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := ZoneBCommand, DELTA := REAL#0.001);
    ASSERT_NEAR(EXPECTED := REAL#40.86, ACTUAL := ZoneACommand, DELTA := REAL#0.01);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
