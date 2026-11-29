(* In simulated time, at the task's 100 ms, five batches finish, one every 2 s, each holding BatchDone
   for five scans: a clean batch (soil 40 %, detergent 4 mS/cm, rinse 0.5 mS/cm) in cycle 10, with
   no operator there, is released; heavy soil with weak detergent (80 %, 2 mS/cm) in cycle 30 is dosed; a dirty rinse
   (2 mS/cm) in cycle 50 is rinsed again; heavy soil with strong detergent (80 %, 4 mS/cm) in cycle
   70 is held for the operator who has come, and the same in cycle 90, after the operator has
   left, is rejected. Each decision holds until the next batch, and each batch counts once, however long
   BatchDone stays on. Catches a clean batch rejected for want of an operator, as this example had
   it, and a batch decided in every scan. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM WasherDecidesEachBatchOnce
VAR
    Washer : TunnelWasherQualityController;
    Cycle : INT;
    Soil : REAL := REAL#40.0;
    Detergent : REAL := REAL#4.0;
    Rinse : REAL := REAL#0.5;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Washer.Initialize();
END_IF;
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
Washer.Update(BatchDone := (Cycle MOD INT#20) >= INT#10 AND (Cycle MOD INT#20) < INT#15, SoilLevel := Soil, Conductivity := Detergent,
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
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Washer.DecisionCount(Decision := INT#1));
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Washer.DecisionCount(Decision := INT#2));
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Washer.DecisionCount(Decision := INT#3));
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Washer.DecisionCount(Decision := INT#4));
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Washer.DecisionCount(Decision := INT#5));
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Each handler on its own, with the reject handler behind it: a handler takes the batches it is
   for, at its limits too, and passes the others on, here to the reject handler, 5. Catches a
   handler that takes a batch it is not for, and limits off by one. *)
TEST_PROGRAM WasherHandlersTakeTheirBatchesAndPassTheRest
VAR
    Release : ReleaseBatchHandler;
    AutoDose : AutoDoseHandler;
    ExtendRinse : ExtendRinseHandler;
    OperatorHold : OperatorHoldHandler;
    Reject : RejectBatchHandler;
    Event : WasherQualityEvent;
END_VAR

Release.SetNext(NextHandler := Reject);
AutoDose.SetNext(NextHandler := Reject);
ExtendRinse.SetNext(NextHandler := Reject);
OperatorHold.SetNext(NextHandler := Reject);
Event.SoilLevel := REAL#70.0;
Event.Conductivity := REAL#4.0;
Event.RinseConductivity := REAL#1.5;
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Release.Handle(Event := Event));
ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := AutoDose.Handle(Event := Event));
ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := ExtendRinse.Handle(Event := Event));
Event.SoilLevel := REAL#80.0;
Event.Conductivity := REAL#2.9;
ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := Release.Handle(Event := Event));
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := AutoDose.Handle(Event := Event));
Event.Conductivity := REAL#3.0;
ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := AutoDose.Handle(Event := Event));
Event.RinseConductivity := REAL#1.6;
ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := ExtendRinse.Handle(Event := Event));
Event.OperatorAvailable := TRUE;
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := OperatorHold.Handle(Event := Event));
Event.OperatorAvailable := FALSE;
ASSERT_EQUAL(EXPECTED := INT#5, ACTUAL := OperatorHold.Handle(Event := Event));
END_TEST_PROGRAM
