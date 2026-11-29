(* In simulated time, at the task's 100 ms: tank 1 rises above 90 % in cycle 10, a new alarm, active
   and unacknowledged. The farm is acknowledged in cycle 20: still active, as the tank is still high,
   but acknowledged. Tank 1 falls below 85 % in cycle 30: back to normal. Tank 4 rises in cycle 40 and
   falls back in cycle 50 before anyone has acknowledged it: no longer active, but still
   unacknowledged, until the acknowledgement in cycle 60. Catches an acknowledgement that clears an
   active alarm, as this example had it, and an alarm forgotten because it cleared by itself. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM TankFarmAcknowledgesAlarmsTheRightWay
VAR
    Farm : FarmNode;
    Cycle : INT;
    Level1 : REAL;
    Level4 : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Farm.Initialize();
END_IF;
Level1 := REAL#50.0;
Level4 := REAL#50.0;
IF Cycle >= 10 AND Cycle < 30 THEN
    Level1 := REAL#92.0;
END_IF;
IF Cycle >= 40 AND Cycle < 50 THEN
    Level4 := REAL#93.0;
END_IF;
Farm.UpdateLevels(Level1 := Level1, Level2 := REAL#50.0, Level3 := REAL#50.0, Level4 := Level4);
IF Cycle = 20 OR Cycle = 60 THEN
    Farm.Acknowledge();
END_IF;
IF Cycle = 10 OR Cycle = 19 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Farm.ActiveAlarmCount);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Farm.UnackedAlarmCount);
ELSIF Cycle = 20 OR Cycle = 29 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Farm.ActiveAlarmCount);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Farm.UnackedAlarmCount);
ELSIF Cycle = 30 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Farm.ActiveAlarmCount);
ELSIF Cycle = 50 OR Cycle = 59 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Farm.ActiveAlarmCount);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Farm.UnackedAlarmCount);
ELSIF Cycle = 60 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Farm.UnackedAlarmCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Area 2 is stopped in cycle 5 through the farm: its two tanks stop, area 1's go on, and they stay
   stopped until the reset in cycle 15. Catches a stop that reaches the wrong area and one that lets
   go by itself. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM TankFarmStopsOneAreaUntilReset
VAR
    Farm : FarmNode;
    Area : IPlantNode;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Farm.Initialize();
END_IF;
IF Cycle = 5 THEN
    Farm.StopArea(AreaIndex := INT#2);
ELSIF Cycle = 15 THEN
    Farm.ResetStops();
END_IF;
IF Cycle = 5 OR Cycle = 14 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Farm.StoppedCount);
    Area := Farm.GetChild(Index := INT#1);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Area.StoppedCount);
ELSIF Cycle = 15 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Farm.StoppedCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Walking the tree visits each of the four tanks once, numbers 1 to 4. Catches an iterator that
   skips a tank or visits one twice. *)
TEST_PROGRAM TankFarmIteratorVisitsEveryTankOnce
VAR
    Farm : FarmNode;
    Area : IPlantNode;
    Tank : IPlantNode;
    AreaNumber : INT;
    TankNumber : INT;
    Visited : INT;
    IdSum : INT;
END_VAR

Farm.Initialize();
FOR AreaNumber := INT#1 TO Farm.ChildCount DO
    Area := Farm.GetChild(Index := AreaNumber);
    FOR TankNumber := INT#1 TO Area.ChildCount DO
        Tank := Area.GetChild(Index := TankNumber);
        Visited := Visited + INT#1;
        IdSum := IdSum + Tank.NodeId;
    END_FOR;
END_FOR;
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Visited);
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := IdSum);
END_TEST_PROGRAM

(* Tanks 1 and 3 are in alarm; acknowledging tank 3 alone, reached through area 2, leaves tank 1's
   alarm unacknowledged. Catches an acknowledgement that spreads beyond its node. *)
TEST_PROGRAM TankFarmAcknowledgesOneTankAlone
VAR
    Farm : FarmNode;
    Area : IPlantNode;
    Tank : IPlantNode;
END_VAR

Farm.Initialize();
Farm.UpdateLevels(Level1 := REAL#95.0, Level2 := REAL#50.0, Level3 := REAL#95.0, Level4 := REAL#50.0);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Farm.UnackedAlarmCount);
Area := Farm.GetChild(Index := INT#2);
Tank := Area.GetChild(Index := INT#1);
Tank.Acknowledge();
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Farm.UnackedAlarmCount);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Farm.ActiveAlarmCount);
END_TEST_PROGRAM
