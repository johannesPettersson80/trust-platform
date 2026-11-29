(* In simulated time, at the task's 50 ms, with the start held on: a vial arrives in cycle 2 and is
   primed; it fills from cycle 3, the fill is done in cycle 30, and after the scale's 300 ms, in
   cycle 37, its 10.0 g is inside the window: complete. It stays there, start or not, until it
   leaves in cycle 50. A second vial arrives in cycle 60, fills from cycle 61, is done in cycle 80,
   and its 9.5 g is outside the window in cycle 87: rejected, with the gate open until it leaves in
   cycle 110. Worked out by hand from the filler's rules. Catches a vial filled twice, a weight
   taken before the scale settles, and a reject gate that closes before the vial is out. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM ClassicFillerFillsEachVialOnce
VAR
    Filler : ClassicFillingController;
    Cycle : INT;
    Weight : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle < 60 THEN
    Weight := REAL#10.0;
ELSE
    Weight := REAL#9.5;
END_IF;
Filler(StartCommand := TRUE, VialPresent := (Cycle >= 2 AND Cycle < 50) OR (Cycle >= 60 AND Cycle < 110),
       FillDone := (Cycle >= 30 AND Cycle < 50) OR (Cycle >= 80 AND Cycle < 110), WeightG := Weight, VolumeMl := REAL#10.0,
       PumpSpeedPct := REAL#45.0, LowWeightG := REAL#9.8, HighWeightG := REAL#10.2);
IF Cycle = 2 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Filler.StateId);
ELSIF Cycle = 3 OR Cycle = 29 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Filler.StateId);
    ASSERT_TRUE(IN := Filler.PumpRun);
ELSIF Cycle = 36 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Filler.StateId);
ELSIF Cycle = 37 OR Cycle = 45 THEN
    ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Filler.StateId);
ELSIF Cycle = 50 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Filler.StateId);
ELSIF Cycle = 87 OR Cycle = 109 THEN
    ASSERT_EQUAL(EXPECTED := INT#40, ACTUAL := Filler.StateId);
    ASSERT_TRUE(IN := Filler.RejectGate);
ELSIF Cycle = 110 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Filler.StateId);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Filler.Completed);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Filler.Rejected);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A vial whose fill never reports done: the pump runs from cycle 3, and when the fill has run for
   5 s, in cycle 104, the filler stops the pump in a fault. A reset in cycle 120 returns it to idle,
   and the same vial, still there, is not filled again. Catches a pump that runs on without end. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM ClassicFillerFaultsWhenAFillTakesTooLong
VAR
    Filler : ClassicFillingController;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Filler(StartCommand := TRUE, VialPresent := Cycle >= 2, FillDone := FALSE, WeightG := REAL#0.0, ResetCommand := Cycle = 120,
       VolumeMl := REAL#10.0, PumpSpeedPct := REAL#45.0, LowWeightG := REAL#9.8, HighWeightG := REAL#10.2);
IF Cycle = 103 THEN
    ASSERT_TRUE(IN := Filler.PumpRun);
ELSIF Cycle = 104 THEN
    ASSERT_TRUE(IN := Filler.Faulted);
    ASSERT_FALSE(IN := Filler.PumpRun);
ELSIF Cycle = 120 OR Cycle = 130 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Filler.StateId);
    IF Cycle = 130 THEN
        TEST_FINISHED();
    END_IF;
END_IF;
END_TEST_PROGRAM
