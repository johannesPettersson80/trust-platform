(* A run of the line in simulated time, 10 ms a cycle, the task's interval: a defect is seen in
   cycles 3 and 4, another in cycle 30, and a long one from cycle 60 to 100. Each fires the solenoid
   once, from its rising edge for 150 ms: on in cycles 3 to 17 and off from cycle 18, on again from
   cycle 30, and on from cycle 60 but off again in cycle 80 while the long defect is still seen.
   Three rejects are counted. Catches a solenoid that follows the defect signal, one that pulses
   again while the defect lasts, and a pulse that comes late. *)
{attribute 'test_cycle' := 'T#10ms'}
TEST_PROGRAM PackagingRejectClassicFiresOncePerDefect
VAR
    Station : ClassicRejectStation;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Station(DefectDetected := Cycle = 3 OR Cycle = 4 OR Cycle = 30 OR (Cycle >= 60 AND Cycle <= 100));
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
