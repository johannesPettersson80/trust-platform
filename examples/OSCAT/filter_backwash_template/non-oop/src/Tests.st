(* A sand filter's backwash in simulated time, at the task's 100 ms: the start comes in cycle 2, the
   flow is good, and the turbidity is 6 NTU until 330 s of the sequence, then 1 NTU. The sequence
   drains until 60 s (step 10, cycle 300), backwashes until 300 s (step 20, cycle 1000, backwash
   valve open) and rinses (step 30, cycle 3100, rinse valve open). From cycle 3302 the filter, with
   0.1 s over 5 s, moves 2 % of the way to 1 NTU per scan: 1 + 5 * 0.98^79 = 2.01 NTU in cycle 3380,
   still rinsing, and 1 + 5 * 0.98^80 = 1.99 in cycle 3381, below the 2 NTU limit, ready for service
   with both valves shut. Catches a sequence without its own clock, a rinse that ends on the raw
   turbidity, 80 scans too early, and valves open in the wrong step. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicBackwashRunsASandFilterThroughItsSteps
VAR
    Backwash : ClassicBackwashController;
    Cycle : INT;
    Turbidity : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle < 3302 THEN
    Turbidity := REAL#6.0;
ELSE
    Turbidity := REAL#1.0;
END_IF;
Backwash(FilterType := INT#1, StartBackwash := Cycle = 2, TurbidityNtu := Turbidity, FlowOk := TRUE);
IF Cycle = 300 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Backwash.SequenceStep);
    ASSERT_FALSE(IN := Backwash.BackwashValve);
ELSIF Cycle = 1000 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Backwash.SequenceStep);
    ASSERT_TRUE(IN := Backwash.BackwashValve);
ELSIF Cycle = 3100 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Backwash.SequenceStep);
    ASSERT_TRUE(IN := Backwash.RinseValve);
    ASSERT_FALSE(IN := Backwash.BackwashValve);
ELSIF Cycle = 3380 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Backwash.SequenceStep);
ELSIF Cycle = 3381 THEN
    ASSERT_EQUAL(EXPECTED := INT#100, ACTUAL := Backwash.SequenceStep);
    ASSERT_TRUE(IN := Backwash.ReadyForService);
    ASSERT_FALSE(IN := Backwash.RinseValve);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A loss of flow during the backwash, in cycle 1000, stops the sequence in a fault (step 90) with
   both valves shut; the fault holds when the flow comes back in cycle 1100, and the next start, in
   cycle 1200, begins again with the drain. Catches a fault that clears itself and a restart that
   takes up the old time. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicBackwashStopsOnALossOfFlow
VAR
    Backwash : ClassicBackwashController;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Backwash(FilterType := INT#1, StartBackwash := Cycle = 2 OR Cycle = 1200, TurbidityNtu := REAL#6.0,
         FlowOk := Cycle < 1000 OR Cycle >= 1100);
IF Cycle = 1000 OR Cycle = 1150 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Backwash.SequenceStep);
    ASSERT_FALSE(IN := Backwash.BackwashValve);
ELSIF Cycle = 1210 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Backwash.SequenceStep);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
