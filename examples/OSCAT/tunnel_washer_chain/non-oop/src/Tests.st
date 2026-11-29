(* In simulated time, at the task's 100 ms, five batches finish, one every 2 s, each holding BatchDone
   for five scans: a clean batch (soil 40 %, detergent 4 mS/cm, rinse 0.5 mS/cm) in cycle 10, with
   no operator there, is released; heavy soil with weak detergent (80 %, 2 mS/cm) in cycle 30 is dosed; a dirty rinse
   (2 mS/cm) in cycle 50 is rinsed again; heavy soil with strong detergent (80 %, 4 mS/cm) in cycle
   70 is held for the operator who has come, and the same in cycle 90, after the operator has
   left, is rejected. Each decision holds until the next batch, and each batch counts once, however long
   BatchDone stays on. Catches a clean batch rejected for want of an operator, as this example had
   it, and a batch decided in every scan. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicWasherDecidesEachBatchOnce
VAR
    Washer : ClassicWasherQuality;
    Cycle : INT;
    Soil : REAL := REAL#40.0;
    Detergent : REAL := REAL#4.0;
    Rinse : REAL := REAL#0.5;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 30 THEN
    Soil := REAL#80.0;
    Detergent := REAL#2.0;
ELSIF Cycle = 50 THEN
    Soil := REAL#40.0;
    Detergent := REAL#4.0;
    Rinse := REAL#2.0;
ELSIF Cycle = 70 THEN
    Soil := REAL#80.0;
    Rinse := REAL#0.5;
END_IF;
Washer(BatchDone := (Cycle MOD INT#20) >= INT#10 AND (Cycle MOD INT#20) < INT#15, SoilLevel := Soil, Conductivity := Detergent,
       RinseConductivity := Rinse, OperatorAvailable := Cycle >= 60 AND Cycle < 90);
IF Cycle = 10 OR Cycle = 29 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Washer.Decision);
ELSIF Cycle = 30 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Washer.Decision);
ELSIF Cycle = 50 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Washer.Decision);
ELSIF Cycle = 70 THEN
    ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Washer.Decision);
ELSIF Cycle = 90 THEN
    ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := Washer.Decision);
ELSIF Cycle = 100 THEN
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Washer.Released);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Washer.Dosed);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Washer.Rinsed);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Washer.Held);
    ASSERT_EQUAL(EXPECTED := UDINT#1, ACTUAL := Washer.Rejected);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
