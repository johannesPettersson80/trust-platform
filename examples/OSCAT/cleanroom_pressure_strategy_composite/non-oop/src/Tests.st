TEST_PROGRAM ClassicCleanroomBranchesOnMode
VAR
    Cascade : ClassicCleanroomCascade;
    NormalCmd : REAL;
    CleaningCmd : REAL;
END_VAR
NormalCmd := Cascade.Update(ModeRequest := INT#1, Room1Pressure := REAL#10.0, Room2Pressure := REAL#5.0, DoorOpen := FALSE);
CleaningCmd := Cascade.Update(ModeRequest := INT#2, Room1Pressure := REAL#10.0, Room2Pressure := REAL#5.0, DoorOpen := FALSE);
ASSERT_TRUE(IN := CleaningCmd > NormalCmd);
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Cascade.ActiveModeId);
END_TEST_PROGRAM

TEST_PROGRAM ClassicCleanroomDamperFollowsTheTotalError
(* With room 1 at 10 Pa and room 2 at 5 Pa: normal mode aims at 15 Pa and 10 Pa, a total error of
   5 + 5 = 10 Pa and a damper command of 2 % per pascal, 20 %; cleaning mode aims at 20 Pa and
   15 Pa, 20 Pa and 40 %; emergency mode aims at 0 Pa and -5 Pa, -20 Pa, held at 0 %. An open door
   raises room 1's alarm with both rooms at their targets. *)
VAR
    Cascade : ClassicCleanroomCascade;
END_VAR

ASSERT_NEAR(EXPECTED := REAL#20.0, ACTUAL := Cascade.Update(ModeRequest := INT#1, Room1Pressure := REAL#10.0, Room2Pressure := REAL#5.0, DoorOpen := FALSE), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#40.0, ACTUAL := Cascade.Update(ModeRequest := INT#2, Room1Pressure := REAL#10.0, Room2Pressure := REAL#5.0, DoorOpen := FALSE), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Cascade.Update(ModeRequest := INT#3, Room1Pressure := REAL#10.0, Room2Pressure := REAL#5.0, DoorOpen := FALSE), DELTA := REAL#0.001);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Cascade.AlarmCount);
ASSERT_NEAR(EXPECTED := REAL#0.0, ACTUAL := Cascade.Update(ModeRequest := INT#1, Room1Pressure := REAL#15.0, Room2Pressure := REAL#10.0, DoorOpen := TRUE), DELTA := REAL#0.001);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Cascade.AlarmCount);
END_TEST_PROGRAM
