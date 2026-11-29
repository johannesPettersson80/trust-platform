(* In simulated time, at the task's 100 ms, the test plays the three drives with their makers' status
   words. Until cycle 10 all three are ready and stopped: ABB 16#0233, Danfoss 16#0207, Siemens
   16#0233; none runs and none has tripped, although Danfoss's bit 1, drive ready, is set. The run
   command comes in cycle 10. From cycle 11 the drives ramp up, running but not yet at speed: ABB
   16#0237, Danfoss 16#0E07 (bit 11 set, bit 8, speed = reference, not yet), Siemens 16#0337 (bit 2
   set, bit 10, speed reached, not yet): all three run. From cycle 15 they are at speed. The pull
   cord is pulled in cycle 30, and the cell stops the drives. Catches a Danfoss drive taken for
   faulted because it is ready, and drives taken for stopped while they ramp, as this example's
   bits had it. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicCellReadsEachMakersStatusWord
VAR
    Cell : ClassicMotorCell;
    Cycle : INT;
    Abb : WORD;
    Danfoss : WORD;
    Siemens : WORD;
END_VAR

Cycle := Cycle + 1;
IF Cycle < 11 THEN
    Abb := WORD#16#0233;
    Danfoss := WORD#16#0207;
    Siemens := WORD#16#0233;
ELSIF Cycle < 15 THEN
    Abb := WORD#16#0237;
    Danfoss := WORD#16#0E07;
    Siemens := WORD#16#0337;
ELSE
    Abb := WORD#16#0337;
    Danfoss := WORD#16#0F07;
    Siemens := WORD#16#0737;
END_IF;
Cell(RunCommand := Cycle >= 10, PullCordOk := Cycle < 30, AbbStatus := Abb, DanfossStatus := Danfoss, SiemensStatus := Siemens);
IF Cycle = 9 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Cell.RunningCount);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Cell.FaultCount);
    ASSERT_FALSE(IN := Cell.RunDrives);
ELSIF Cycle = 10 THEN
    ASSERT_TRUE(IN := Cell.RunDrives);
ELSIF Cycle = 12 OR Cycle = 20 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Cell.RunningCount);
ELSIF Cycle = 30 THEN
    ASSERT_FALSE(IN := Cell.RunDrives);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* The Danfoss drive trips in cycle 5 while the cell stands still: 16#0208, bit 3, trip. The fault
   counts at once, tagged 16#20000000 for the Danfoss drive, and the run command in cycle 10 does
   not start the cell. Catches a fault that is seen only while the drives run, as this example had
   it. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicCellSeesAFaultAtRest
VAR
    Cell : ClassicMotorCell;
    Cycle : INT;
    Danfoss : WORD;
END_VAR

Cycle := Cycle + 1;
IF Cycle < 5 THEN
    Danfoss := WORD#16#0207;
ELSE
    Danfoss := WORD#16#0208;
END_IF;
Cell(RunCommand := Cycle >= 10, PullCordOk := TRUE, AbbStatus := WORD#16#0233, DanfossStatus := Danfoss,
     SiemensStatus := WORD#16#0233);
IF Cycle = 5 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Cell.FaultCount);
    ASSERT_EQUAL(EXPECTED := DWORD#16#20000000, ACTUAL := Cell.LastFaultCode);
ELSIF Cycle = 10 THEN
    ASSERT_FALSE(IN := Cell.RunDrives);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
