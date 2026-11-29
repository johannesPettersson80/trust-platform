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
TEST_PROGRAM CellReadsEachMakersStatusWord
VAR
    Cell : MotorCell;
    Cycle : INT;
    Abb : WORD;
    Danfoss : WORD;
    Siemens : WORD;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Cell.Initialize();
END_IF;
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
Cell.ReadStatus(AbbStatus := Abb, DanfossStatus := Danfoss, SiemensStatus := Siemens);
Cell.Update(RunCommand := Cycle >= 10, PullCordOk := Cycle < 30, SpeedHz := REAL#40.0);
IF Cycle = 9 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Cell.RunningCount);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Cell.FaultCount);
    ASSERT_FALSE(IN := Cell.RunAllowed);
ELSIF Cycle = 10 THEN
    ASSERT_TRUE(IN := Cell.RunAllowed);
ELSIF Cycle = 12 OR Cycle = 20 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Cell.RunningCount);
ELSIF Cycle = 30 THEN
    ASSERT_FALSE(IN := Cell.RunAllowed);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* The Danfoss drive trips in cycle 5 while the cell stands still: 16#0208, bit 3, trip. The fault
   counts at once, tagged 16#20000000 for the Danfoss drive, and the run command in cycle 10 does
   not start the cell. Catches a fault that is seen only while the drives run, as this example had
   it. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM CellSeesAFaultAtRest
VAR
    Cell : MotorCell;
    Cycle : INT;
    Danfoss : WORD;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Cell.Initialize();
END_IF;
IF Cycle < 5 THEN
    Danfoss := WORD#16#0207;
ELSE
    Danfoss := WORD#16#0208;
END_IF;
Cell.ReadStatus(AbbStatus := WORD#16#0233, DanfossStatus := Danfoss, SiemensStatus := WORD#16#0233);
Cell.Update(RunCommand := Cycle >= 10, PullCordOk := TRUE, SpeedHz := REAL#40.0);
IF Cycle = 5 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Cell.FaultCount);
    ASSERT_EQUAL(EXPECTED := DWORD#16#20000000, ACTUAL := Cell.LastFaultCode);
ELSIF Cycle = 10 THEN
    ASSERT_FALSE(IN := Cell.RunAllowed);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Each adapter on its own, with its maker's real words: a ready Danfoss drive, 16#0207, neither runs
   nor has tripped; ramping, 16#0E07, it runs; tripped, 16#0208, it has a fault tagged 16#20000000. A
   ramping Siemens drive, 16#0337, runs; a tripped ABB drive, 16#0238, has a fault tagged
   16#10000000. A stop command leaves the running state to the status word: the Danfoss drive still
   ramping down after Stop is still running. Catches an adapter with another maker's bits and a stop
   that pretends the drive has stopped. *)
TEST_PROGRAM AdaptersReadTheirMakersBits
VAR
    Abb : AbbAcs580Adapter;
    Danfoss : DanfossFc302Adapter;
    Siemens : SiemensG120Adapter;
END_VAR

Danfoss.ReadStatus(StatusWord := WORD#16#0207, SpeedRaw := INT#0);
ASSERT_FALSE(IN := Danfoss.IsRunning OR Danfoss.HasFault);
Danfoss.ReadStatus(StatusWord := WORD#16#0E07, SpeedRaw := INT#215);
ASSERT_TRUE(IN := Danfoss.IsRunning);
ASSERT_NEAR(EXPECTED := REAL#21.5, ACTUAL := Danfoss.ActualSpeedHz, DELTA := REAL#0.001);
Danfoss.Stop();
ASSERT_TRUE(IN := Danfoss.IsRunning);
Danfoss.ReadStatus(StatusWord := WORD#16#0208, SpeedRaw := INT#0);
ASSERT_TRUE(IN := Danfoss.HasFault);
ASSERT_EQUAL(EXPECTED := DWORD#16#20000000, ACTUAL := Danfoss.FaultCode);
Siemens.ReadStatus(StatusWord := WORD#16#0337, SpeedRaw := INT#0);
ASSERT_TRUE(IN := Siemens.IsRunning);
ASSERT_FALSE(IN := Siemens.HasFault);
Abb.ReadStatus(StatusWord := WORD#16#0238, SpeedRaw := INT#0);
ASSERT_FALSE(IN := Abb.IsRunning);
ASSERT_EQUAL(EXPECTED := DWORD#16#10000000, ACTUAL := Abb.FaultCode);
END_TEST_PROGRAM
