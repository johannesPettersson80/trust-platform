TEST_PROGRAM ClassicDosingBranchesOnCommandType
VAR
    Scheduler : ClassicDosingScheduler;
END_VAR

ASSERT_TRUE(IN := Scheduler.Enqueue(CommandType := INT#1));
ASSERT_TRUE(IN := Scheduler.ExecuteNext(CalibrationValid := TRUE, TankLevelMl := REAL#1000.0, CurrentPH := REAL#7.2));
ASSERT_EQUAL(EXPECTED := DWORD#16#C001, ACTUAL := Scheduler.LastCommandId);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Scheduler.ExecutedCount);
END_TEST_PROGRAM

TEST_PROGRAM ClassicDosingRejectionIsFinalAndCountedOnce
(* A chlorine dose refused for a bad calibration counts one rejection and leaves the queue; an
   execution with nothing queued counts none; the queue then takes an alum dose (16#C002, 250 ml),
   which runs with the calibration valid, 1000 ml in the tank and a pH of 7.0. *)
VAR
    Scheduler : ClassicDosingScheduler;
END_VAR

ASSERT_TRUE(IN := Scheduler.Enqueue(CommandType := INT#1));
ASSERT_FALSE(IN := Scheduler.ExecuteNext(CalibrationValid := FALSE, TankLevelMl := REAL#1000.0, CurrentPH := REAL#7.0));
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Scheduler.RejectedCount);
ASSERT_FALSE(IN := Scheduler.ExecuteNext(CalibrationValid := TRUE, TankLevelMl := REAL#1000.0, CurrentPH := REAL#7.0));
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Scheduler.RejectedCount);
ASSERT_TRUE(IN := Scheduler.Enqueue(CommandType := INT#2));
ASSERT_TRUE(IN := Scheduler.ExecuteNext(CalibrationValid := TRUE, TankLevelMl := REAL#1000.0, CurrentPH := REAL#7.0));
ASSERT_EQUAL(EXPECTED := DWORD#16#C002, ACTUAL := Scheduler.LastCommandId);
END_TEST_PROGRAM
