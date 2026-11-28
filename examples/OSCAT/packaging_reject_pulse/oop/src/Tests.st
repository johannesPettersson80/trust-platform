(* Without a defect the solenoid stays off and nothing is counted. Catches a station that fires on
   its first call. *)
TEST_PROGRAM PackagingRejectStationStaysOffWithoutDefect
VAR
    Station : RejectStation;
END_VAR

Station.Initialize();
ASSERT_FALSE(IN := Station.Update(DefectDetected := FALSE));
ASSERT_EQUAL(EXPECTED := DWORD#0, ACTUAL := Station.RejectCount);
END_TEST_PROGRAM

(* A run of the line in simulated time, 10 ms a cycle, the task's interval: a defect is seen in
   cycles 3 and 4, another in cycle 30, and a long one from cycle 60 to 100. Each fires the solenoid
   once, from its rising edge for 150 ms: on in cycles 3 to 17 and off from cycle 18, on again from
   cycle 30, and on from cycle 60 but off again in cycle 80 while the long defect is still seen.
   Three rejects are counted. Catches a solenoid that follows the defect signal, one that pulses
   again while the defect lasts, and a pulse that comes late. *)
{attribute 'test_cycle' := 'T#10ms'}
TEST_PROGRAM PackagingRejectStationFiresOncePerDefect
VAR
    Station : RejectStation;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Station.Initialize();
    Station.Configure(RejectTime := T#150ms);
END_IF;
Station.Update(DefectDetected := Cycle = 3 OR Cycle = 4 OR Cycle = 30 OR (Cycle >= 60 AND Cycle <= 100));
IF Cycle = 2 THEN
    ASSERT_FALSE(IN := Station.RejectSolenoid);
ELSIF Cycle = 3 OR Cycle = 17 OR Cycle = 30 OR Cycle = 60 THEN
    ASSERT_TRUE(IN := Station.RejectSolenoid);
ELSIF Cycle = 18 OR Cycle = 45 OR Cycle = 80 THEN
    ASSERT_FALSE(IN := Station.RejectSolenoid);
ELSIF Cycle = 110 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#3, ACTUAL := Station.RejectCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Two defects 70 ms apart, in cycles 3 and 10: the second comes while the first pulse runs, and TP_X
   starts the pulse again from it, so the solenoid stays on from cycle 3 to cycle 24 and goes off in
   cycle 25, 150 ms after the second defect, and both are counted. Catches a station that ends the
   stroke 150 ms after the first defect and lets the second package pass. *)
{attribute 'test_cycle' := 'T#10ms'}
TEST_PROGRAM PackagingRejectStationRestartsForADefectDuringThePulse
VAR
    Station : RejectStation;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Station.Initialize();
    Station.Configure(RejectTime := T#150ms);
END_IF;
Station.Update(DefectDetected := Cycle = 3 OR Cycle = 10);
IF Cycle = 18 OR Cycle = 24 THEN
    ASSERT_TRUE(IN := Station.RejectSolenoid);
ELSIF Cycle = 25 THEN
    ASSERT_FALSE(IN := Station.RejectSolenoid);
    ASSERT_EQUAL(EXPECTED := DWORD#2, ACTUAL := Station.RejectCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A reject time of 80 ms gives a stroke of 8 cycles: on in cycles 3 to 10, off in cycle 11. Catches
   a configured time that is not used. *)
{attribute 'test_cycle' := 'T#10ms'}
TEST_PROGRAM PackagingRejectStationTakesItsConfiguredTime
VAR
    Station : RejectStation;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Station.Initialize();
    Station.Configure(RejectTime := T#80ms);
    ASSERT_EQUAL(EXPECTED := T#80ms, ACTUAL := Station.RejectTime);
END_IF;
Station.Update(DefectDetected := Cycle = 3);
IF Cycle = 10 THEN
    ASSERT_TRUE(IN := Station.RejectSolenoid);
ELSIF Cycle = 11 THEN
    ASSERT_FALSE(IN := Station.RejectSolenoid);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Two stations keep their own pulse and count: a defect at station A fires A only. Catches state
   shared between instances. *)
TEST_PROGRAM PackagingRejectStationTwoStationsAreIndependent
VAR
    StationA : RejectStation;
    StationB : RejectStation;
END_VAR

StationA.Initialize();
StationB.Initialize();
StationA.Update(DefectDetected := TRUE);
StationB.Update(DefectDetected := FALSE);
ASSERT_TRUE(IN := StationA.RejectSolenoid);
ASSERT_FALSE(IN := StationB.RejectSolenoid);
ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := StationA.RejectCount);
ASSERT_EQUAL(EXPECTED := DWORD#0, ACTUAL := StationB.RejectCount);
END_TEST_PROGRAM
