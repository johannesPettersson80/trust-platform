(* In simulated time, at the task's 100 ms: tank 1 rises above 90 % in cycle 10, a new alarm,
   active and unacknowledged. The operator acknowledges in cycle 20: still active, as the tank is
   still high, but acknowledged. Tank 1 falls below 85 % in cycle 30: back to normal. Tank 4 rises in
   cycle 40 and falls back in cycle 50 before anyone has acknowledged it: no longer active, but still
   unacknowledged, until the acknowledgement in cycle 60. Catches an acknowledgement that clears an
   active alarm, as this example had it, and an alarm forgotten because it cleared by itself. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicTankFarmAcknowledgesAlarmsTheRightWay
VAR
    Farm : TankFarmClassic;
    Cycle : INT;
    Levels : ARRAY[1..4] OF REAL;
END_VAR

Cycle := Cycle + 1;
Levels[1] := REAL#50.0;
Levels[2] := REAL#50.0;
Levels[3] := REAL#50.0;
Levels[4] := REAL#50.0;
IF Cycle >= 10 AND Cycle < 30 THEN
    Levels[1] := REAL#92.0;
END_IF;
IF Cycle >= 40 AND Cycle < 50 THEN
    Levels[4] := REAL#93.0;
END_IF;
Farm(Levels := Levels, Acknowledge := Cycle = 20 OR Cycle = 60);
IF Cycle = 10 OR Cycle = 19 THEN
    ASSERT_TRUE(IN := Farm.AlarmActive[1] AND Farm.AlarmUnacked[1]);
ELSIF Cycle = 20 OR Cycle = 29 THEN
    ASSERT_TRUE(IN := Farm.AlarmActive[1]);
    ASSERT_FALSE(IN := Farm.AlarmUnacked[1]);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Farm.ActiveCount);
ELSIF Cycle = 30 THEN
    ASSERT_FALSE(IN := Farm.AlarmActive[1] OR Farm.AlarmUnacked[1]);
ELSIF Cycle = 50 OR Cycle = 59 THEN
    ASSERT_FALSE(IN := Farm.AlarmActive[4]);
    ASSERT_TRUE(IN := Farm.AlarmUnacked[4]);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Farm.UnackedCount);
ELSIF Cycle = 60 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Farm.UnackedCount);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Farm.ActiveCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Area 2 is stopped in cycle 5: tanks 3 and 4 stop, tanks 1 and 2 go on, and they stay stopped after
   the command has gone, until the reset in cycle 15. Catches a stop that reaches the wrong area and
   one that lets go by itself. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicTankFarmStopsOneAreaUntilReset
VAR
    Farm : TankFarmClassic;
    Cycle : INT;
    Levels : ARRAY[1..4] OF REAL;
END_VAR

Cycle := Cycle + 1;
Farm(Levels := Levels, StopArea2 := Cycle = 5, ResetStops := Cycle = 15);
IF Cycle = 5 OR Cycle = 14 THEN
    ASSERT_TRUE(IN := Farm.Stopped[3] AND Farm.Stopped[4]);
    ASSERT_FALSE(IN := Farm.Stopped[1] OR Farm.Stopped[2]);
ELSIF Cycle = 15 THEN
    ASSERT_FALSE(IN := Farm.Stopped[3] OR Farm.Stopped[4]);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
