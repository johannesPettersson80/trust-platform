(* A hoist drive that reports a fault, bit 3 of its status word, stops the lift at once: the crane
   goes to 90 and the fault code is the ABB namespace, 16#A0000000, with the drive's code, 16#44.
   Catches a fault bit read from the wrong place and a code without its namespace. *)
TEST_PROGRAM ClassicCraneDecodesFaultAndStateInline
VAR
    Crane : ClassicCraneController;
END_VAR

Crane(HoistStatus := WORD#16#0008, HoistFaultWord := WORD#16#0044, TravelStatus := WORD#16#0400, TravelFaultWord := WORD#16#0000, LiftCommand := TRUE);
ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Crane.StateId);
ASSERT_EQUAL(EXPECTED := DWORD#16#A0000044, ACTUAL := Crane.NormalizedFaultCode);
ASSERT_FALSE(IN := Crane.HoistUp);
ASSERT_TRUE(IN := Crane.Alarm);
END_TEST_PROGRAM

(* Lifting into the upper limit stops the hoist in a fault. With the limit still made, a reset
   parks the crane, lift is refused and lowering is allowed. Catches a controller that lifts on
   through the limit, as this one did before, and a reset that the made limit blocks. *)
TEST_PROGRAM ClassicCraneStopsAtTheUpperLimitAndResets
VAR
    Crane : ClassicCraneController;
END_VAR

Crane(LiftCommand := TRUE, LowerCommand := FALSE, UpperLimit := FALSE, ResetCommand := FALSE);
ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Crane.StateId);
ASSERT_TRUE(IN := Crane.HoistUp);
Crane(LiftCommand := TRUE, LowerCommand := FALSE, UpperLimit := TRUE, ResetCommand := FALSE);
ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Crane.StateId);
ASSERT_FALSE(IN := Crane.HoistUp);
Crane(LiftCommand := FALSE, LowerCommand := FALSE, UpperLimit := TRUE, ResetCommand := TRUE);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Crane.StateId);
Crane(LiftCommand := TRUE, LowerCommand := FALSE, UpperLimit := TRUE, ResetCommand := FALSE);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Crane.StateId);
Crane(LiftCommand := FALSE, LowerCommand := TRUE, UpperLimit := TRUE, ResetCommand := FALSE);
ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Crane.StateId);
ASSERT_TRUE(IN := Crane.HoistDown);
END_TEST_PROGRAM

(* In simulated time, at 50 ms a cycle, the crane task's cycle time: lift for 30 cycles, stop for
   10 and lower from cycle 41. ONTIME adds, in each cycle the hoist runs, the time since its call
   before, and nothing in its first call: 1 whole second by cycle 30, the same while parked, and 2
   from cycle 51, as in the OOP project. Lowering runs the hoist as lifting does, and the hoist has
   started twice. Catches lowering left out of the hoist's use and a meter that counts while the
   crane is parked. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM ClassicCraneCountsTheHoistsOperatingTime
VAR
    Crane : ClassicCraneController;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Crane(LiftCommand := Cycle <= 30, LowerCommand := Cycle > 40);
IF Cycle = 30 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Crane.StateId);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Crane.HoistRunSeconds);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Crane.HoistStarts);
ELSIF Cycle = 40 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Crane.StateId);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Crane.HoistRunSeconds);
ELSIF Cycle = 60 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Crane.StateId);
    ASSERT_TRUE(IN := Crane.HoistDown);
    ASSERT_EQUAL(EXPECTED := UDINT#2, ACTUAL := Crane.HoistRunSeconds);
    ASSERT_EQUAL(EXPECTED := UDINT#2, ACTUAL := Crane.HoistStarts);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
