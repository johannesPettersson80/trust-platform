(* In simulated time, at the task's 50 ms, with a Siemens drive that the test plays: while the run
   command is on, its status word ZSW1 shows operation enabled, 16#0337, and the bowl gains 100 rpm a
   scan, up to 6500 rpm; from 6000 rpm the word also shows the comparison speed reached, bit 10,
   16#0737. Cleaning and a discharge selected at rest, in cycles 1 to 5, open nothing. Start is
   pressed in cycle 10: the bowl spins up, running but not yet at speed in cycle 40, at 3000 rpm, and
   at speed in cycle 70, at 6000 rpm, when production opens the feed valve. A discharge request in
   cycles 100 to 103 discharges with the feed closed; cleaning selected from cycle 120 closes the feed
   and opens the CIP valve, the drive still running; the start command off in cycle 140 stops the
   drive and closes every valve. Worked out by hand. Catches cleaning or a discharge at rest, a drive
   spinning up read as stopped through bit 10, and cleaning with the drive stopped, all as this
   example had them. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM ClassicSeparatorSpinsUpProducesCleansAndStops
VAR
    Separator : ClassicDairySeparator;
    Cycle : INT;
    SpeedRpm : REAL;
    Status : WORD := WORD#16#0233;
END_VAR

Cycle := Cycle + 1;
IF Separator.DriveRun THEN
    SpeedRpm := MIN(SpeedRpm + REAL#100.0, REAL#6500.0);
    IF SpeedRpm >= REAL#6000.0 THEN
        Status := WORD#16#0737;
    ELSE
        Status := WORD#16#0337;
    END_IF;
ELSE
    Status := WORD#16#0233;
END_IF;
Separator(StartCommand := (Cycle >= 10) AND (Cycle < 140), DischargeRequest := (Cycle <= 5) OR ((Cycle >= 100) AND (Cycle <= 103)),
          CipMode := (Cycle <= 5) OR (Cycle >= 120), UseSiemens := TRUE, StatusWord := Status, SpeedFeedbackRpm := SpeedRpm,
          VibrationMmS := REAL#2.0);
IF Cycle = 5 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Separator.StateId);
    ASSERT_FALSE(IN := Separator.CipValveOpen);
    ASSERT_FALSE(IN := Separator.DischargeValveOpen);
ELSIF Cycle = 40 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Separator.StateId);
    ASSERT_TRUE(IN := Separator.DriveRunning);
    ASSERT_FALSE(IN := Separator.FeedValveOpen);
ELSIF Cycle = 69 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Separator.StateId);
ELSIF Cycle = 70 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Separator.StateId);
    ASSERT_TRUE(IN := Separator.FeedValveOpen);
ELSIF Cycle = 100 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Separator.StateId);
    ASSERT_TRUE(IN := Separator.DischargeValveOpen);
    ASSERT_FALSE(IN := Separator.FeedValveOpen);
ELSIF Cycle = 104 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Separator.StateId);
ELSIF Cycle = 120 THEN
    ASSERT_EQUAL(EXPECTED := INT#40, ACTUAL := Separator.StateId);
    ASSERT_TRUE(IN := Separator.CipValveOpen);
    ASSERT_FALSE(IN := Separator.FeedValveOpen);
    ASSERT_TRUE(IN := Separator.DriveRun);
ELSIF Cycle = 140 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Separator.StateId);
    ASSERT_FALSE(IN := Separator.DriveRun);
    ASSERT_FALSE(IN := Separator.CipValveOpen);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* In simulated time, at the task's 50 ms, with an ABB drive that the test plays: running at its
   setpoint, 16#0337, at 6500 rpm while the run command is on; ready and stopped, 16#0233, at 0 rpm
   while it is off. Start is held from cycle 1: spin-up in cycle 1, production in cycle 2. A vibration
   of 9.5 mm/s in cycle 10 is a fault: the drive stops, the feed closes, and the fault code is ABB's
   tag with F1, 16#D00000F1. The vibration has gone from cycle 11, but the fault holds until the reset
   in cycle 15, which leaves the separator idle although start is still held: it takes a new press,
   in cycle 21. In cycle 30 the bowl drops to 5800 rpm while producing: a loss of speed, 16#D00000F2,
   reset in cycle 35. In cycle 40 the drive trips at rest, 16#0238, with ABB's fault 16#2310,
   overcurrent: 16#D0002310, and a reset in cycle 45, while it is still tripped, changes nothing.
   Worked out by hand. Catches a fault that never resets, as this example had it, a reset that
   restarts the bowl by itself, and a reset that clears a fault whose cause is still there. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM ClassicSeparatorFaultHoldsUntilReset
VAR
    Separator : ClassicDairySeparator;
    Cycle : INT;
    Status : WORD;
    SpeedRpm : REAL;
    Vibration : REAL;
    FaultNumber : WORD;
END_VAR

Cycle := Cycle + 1;
IF Separator.DriveRun THEN
    Status := WORD#16#0337;
    SpeedRpm := REAL#6500.0;
ELSE
    Status := WORD#16#0233;
    SpeedRpm := REAL#0.0;
END_IF;
Vibration := REAL#3.0;
IF Cycle = 10 THEN
    Vibration := REAL#9.5;
ELSIF Cycle = 30 THEN
    SpeedRpm := REAL#5800.0;
ELSIF Cycle >= 40 THEN
    Status := WORD#16#0238;
    FaultNumber := WORD#16#2310;
END_IF;
Separator(StartCommand := Cycle <> 20, FaultReset := (Cycle = 15) OR (Cycle = 35) OR (Cycle = 45), UseSiemens := FALSE,
          StatusWord := Status, SpeedFeedbackRpm := SpeedRpm, VibrationMmS := Vibration, FaultRaw := FaultNumber);
IF Cycle = 2 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Separator.StateId);
ELSIF Cycle = 10 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Separator.StateId);
    ASSERT_EQUAL(EXPECTED := DWORD#16#D00000F1, ACTUAL := Separator.FaultCode);
    ASSERT_FALSE(IN := Separator.DriveRun);
    ASSERT_FALSE(IN := Separator.FeedValveOpen);
ELSIF Cycle = 14 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Separator.StateId);
ELSIF Cycle = 15 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Separator.StateId);
    ASSERT_EQUAL(EXPECTED := DWORD#0, ACTUAL := Separator.FaultCode);
ELSIF Cycle = 19 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Separator.StateId);
    ASSERT_FALSE(IN := Separator.DriveRun);
ELSIF Cycle = 21 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Separator.StateId);
ELSIF Cycle = 30 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Separator.StateId);
    ASSERT_EQUAL(EXPECTED := DWORD#16#D00000F2, ACTUAL := Separator.FaultCode);
ELSIF Cycle = 35 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Separator.StateId);
ELSIF Cycle = 40 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Separator.StateId);
    ASSERT_EQUAL(EXPECTED := DWORD#16#D0002310, ACTUAL := Separator.FaultCode);
ELSIF Cycle = 45 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Separator.StateId);
    ASSERT_EQUAL(EXPECTED := DWORD#16#D0002310, ACTUAL := Separator.FaultCode);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
