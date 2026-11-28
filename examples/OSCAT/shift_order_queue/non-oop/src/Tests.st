TEST_PROGRAM ShiftOrderQueueClassicReturnsFirstOrderFirst
VAR
    ShiftQueue : FIFO_16;
END_VAR

ShiftQueue(DIN := DWORD#0, E := TRUE, RD := FALSE, WD := FALSE, RST := TRUE);
ShiftQueue(DIN := DWORD#16#3001, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
ShiftQueue(DIN := DWORD#16#3002, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
ShiftQueue(DIN := DWORD#0, E := TRUE, RD := TRUE, WD := FALSE, RST := FALSE);

ASSERT_EQUAL(EXPECTED := DWORD#16#3001, ACTUAL := ShiftQueue.DOUT);
END_TEST_PROGRAM

(* A shift in simulated time, one event a cycle of 100 ms: order 16#3001 comes in cycle 1 and the
   idle line starts it at once; 16#3002 comes in cycle 3 and 16#3003 in cycle 5 and wait; the line
   is done in cycle 7 and pulls 16#3002; the shift ends in cycle 9 with one order waiting and one in
   progress, so two carry over; the line is done in cycles 11 and 13 and pulls 16#3003, then finds
   nothing (0). Catches an idle line that does not pull a waiting order, orders worked in the wrong
   order, a count that drifts, and a carry-over that forgets the order in progress. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ShiftOrderQueueClassicRunsAShift
VAR
    Queue : ClassicShiftOrderQueue;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Queue(NewOrder := Cycle = 1 OR Cycle = 3 OR Cycle = 5,
      OrderId := SEL(G := Cycle >= 5, IN0 := SEL(G := Cycle >= 3, IN0 := DWORD#16#3001, IN1 := DWORD#16#3002), IN1 := DWORD#16#3003),
      OrderDone := Cycle = 7 OR Cycle = 11 OR Cycle = 13,
      ShiftEnd := Cycle = 9);
IF Cycle = 1 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#3001, ACTUAL := Queue.CurrentOrder);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Queue.WaitingCount);
ELSIF Cycle = 5 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Queue.WaitingCount);
ELSIF Cycle = 7 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#3002, ACTUAL := Queue.CurrentOrder);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Queue.WaitingCount);
ELSIF Cycle = 9 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Queue.CarriedOver);
ELSIF Cycle = 11 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#3003, ACTUAL := Queue.CurrentOrder);
ELSIF Cycle = 13 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#0, ACTUAL := Queue.CurrentOrder);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Queue.WaitingCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
