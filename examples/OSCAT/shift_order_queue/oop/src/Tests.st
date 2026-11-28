TEST_PROGRAM ShiftOrderQueueComponentReturnsFirstOrderFirst
VAR
    ShiftQueue : DwordFifo16;
END_VAR

ShiftQueue.Initialize();
ShiftQueue.Reset();

ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#3001));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#3002));
ASSERT_TRUE(IN := ShiftQueue.TryPop());
ASSERT_EQUAL(EXPECTED := DWORD#16#3001, ACTUAL := ShiftQueue.Value);
END_TEST_PROGRAM

(* Multi-shift FIFO test: pushes four shift orders then pops them.
   Verifies FIFO ordering across more than two operations and that
   Empty/non-Empty transitions reflect the queue contents. *)
TEST_PROGRAM ShiftOrderQueuePreservesFifoOrderForMultipleShifts
VAR
    ShiftQueue : DwordFifo16;
END_VAR

ShiftQueue.Initialize();
ShiftQueue.Reset();

ShiftQueue.Push(Value := DWORD#16#4001);
ShiftQueue.Push(Value := DWORD#16#4002);
ShiftQueue.Push(Value := DWORD#16#4003);
ShiftQueue.Push(Value := DWORD#16#4004);
ASSERT_FALSE(IN := ShiftQueue.Empty);

ShiftQueue.TryPop();
ASSERT_EQUAL(EXPECTED := DWORD#16#4001, ACTUAL := ShiftQueue.Value);
ShiftQueue.TryPop();
ASSERT_EQUAL(EXPECTED := DWORD#16#4002, ACTUAL := ShiftQueue.Value);
ShiftQueue.TryPop();
ASSERT_EQUAL(EXPECTED := DWORD#16#4003, ACTUAL := ShiftQueue.Value);
ShiftQueue.TryPop();
ASSERT_EQUAL(EXPECTED := DWORD#16#4004, ACTUAL := ShiftQueue.Value);
ASSERT_TRUE(IN := ShiftQueue.Empty);
END_TEST_PROGRAM

(* Empty contract: after Initialize+Reset the queue is Empty and
   TryPop returns FALSE without faulting. Validates the safe-default
   state for a freshly composed component. *)
TEST_PROGRAM ShiftOrderQueueEmptyAfterReset
VAR
    ShiftQueue : DwordFifo16;
END_VAR

ShiftQueue.Initialize();
ShiftQueue.Reset();
ASSERT_TRUE(IN := ShiftQueue.Empty);
ASSERT_FALSE(IN := ShiftQueue.Full);
ASSERT_FALSE(IN := ShiftQueue.TryPop());
ASSERT_TRUE(IN := ShiftQueue.Empty);
END_TEST_PROGRAM

(* Capacity boundary: 16 successful pushes fills the queue; the 17th
   push must return FALSE without corrupting contents. *)
TEST_PROGRAM ShiftOrderQueueRefusesOverflow
VAR
    ShiftQueue : DwordFifo16;
END_VAR

ShiftQueue.Initialize();
ShiftQueue.Reset();
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5001));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5002));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5003));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5004));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5005));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5006));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5007));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5008));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5009));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#500A));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#500B));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#500C));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#500D));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#500E));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#500F));
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#5010));
ASSERT_TRUE(IN := ShiftQueue.Full);
(* 17th push: refused, no overflow *)
ASSERT_FALSE(IN := ShiftQueue.Push(Value := DWORD#16#5FFF));
(* Front of queue is still the oldest (5001) - FIFO order preserved *)
ASSERT_TRUE(IN := ShiftQueue.TryPop());
ASSERT_EQUAL(EXPECTED := DWORD#16#5001, ACTUAL := ShiftQueue.Value);
END_TEST_PROGRAM

(* Push-pop interleaving: pushing after a pop must keep FIFO ordering
   intact. Catches a class of bug where TryPop side-effects corrupt
   subsequent push positions. *)
TEST_PROGRAM ShiftOrderQueuePushPopInterleavingKeepsOrder
VAR
    ShiftQueue : DwordFifo16;
END_VAR

ShiftQueue.Initialize();
ShiftQueue.Reset();
ShiftQueue.Push(Value := DWORD#16#6001);
ShiftQueue.Push(Value := DWORD#16#6002);
ASSERT_TRUE(IN := ShiftQueue.TryPop());
ASSERT_EQUAL(EXPECTED := DWORD#16#6001, ACTUAL := ShiftQueue.Value);
(* Push a third order onto the back (6002 still queued) *)
ShiftQueue.Push(Value := DWORD#16#6003);
(* Pop must give 6002 next (FIFO order, not LIFO) *)
ASSERT_TRUE(IN := ShiftQueue.TryPop());
ASSERT_EQUAL(EXPECTED := DWORD#16#6002, ACTUAL := ShiftQueue.Value);
ASSERT_TRUE(IN := ShiftQueue.TryPop());
ASSERT_EQUAL(EXPECTED := DWORD#16#6003, ACTUAL := ShiftQueue.Value);
ASSERT_TRUE(IN := ShiftQueue.Empty);
END_TEST_PROGRAM

(* Reset clears the queue mid-run: after pushing values, Reset must
   restore Empty so subsequent operators do not re-process stale orders. *)
TEST_PROGRAM ShiftOrderQueueResetClearsResidualState
VAR
    ShiftQueue : DwordFifo16;
END_VAR

ShiftQueue.Initialize();
ShiftQueue.Reset();
ShiftQueue.Push(Value := DWORD#16#7001);
ShiftQueue.Push(Value := DWORD#16#7002);
ASSERT_FALSE(IN := ShiftQueue.Empty);
(* Reset mid-run *)
ShiftQueue.Reset();
ASSERT_TRUE(IN := ShiftQueue.Empty);
ASSERT_FALSE(IN := ShiftQueue.Full);
ASSERT_FALSE(IN := ShiftQueue.TryPop());
(* Queue is reusable after reset *)
ASSERT_TRUE(IN := ShiftQueue.Push(Value := DWORD#16#8001));
ASSERT_TRUE(IN := ShiftQueue.TryPop());
ASSERT_EQUAL(EXPECTED := DWORD#16#8001, ACTUAL := ShiftQueue.Value);
END_TEST_PROGRAM

(* A shift in simulated time, one event a cycle of 100 ms: order 16#3001 comes in cycle 1 and the
   idle line starts it at once; 16#3002 comes in cycle 3 and 16#3003 in cycle 5 and wait; the line
   is done in cycle 7 and pulls 16#3002; the shift ends in cycle 9 with one order waiting and one in
   progress, so two carry over; the line is done in cycles 11 and 13 and pulls 16#3003, then finds
   nothing (0). Catches an idle line that does not pull a waiting order, orders worked in the wrong
   order, a count that drifts, and a carry-over that forgets the order in progress. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ShiftOrderQueueRunsAShift
VAR
    Queue : ShiftOrderQueue;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Queue.Initialize(BacklogLimit := INT#8);
END_IF;
Queue.Update(NewOrder := Cycle = 1 OR Cycle = 3 OR Cycle = 5,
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

(* A backlog builds up while the line works its first order: orders 1 to 9 come in the odd cycles 1
   to 17, the line starts order 1 and the other eight wait, which reaches the backlog limit of 8 at
   cycle 17 and not before; the line is done in cycle 19 and pulls order 2, and the backlog clears.
   Catches a backlog that counts the order in progress, and one that does not clear. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ShiftOrderQueueFlagsABacklog
VAR
    Queue : ShiftOrderQueue;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Queue.Initialize(BacklogLimit := INT#8);
END_IF;
Queue.Update(NewOrder := (Cycle MOD 2 = 1) AND Cycle <= 17,
             OrderId := INT_TO_DWORD((Cycle + 1) / 2),
             OrderDone := Cycle = 19,
             ShiftEnd := FALSE);
IF Cycle = 15 THEN
    ASSERT_FALSE(IN := Queue.Backlog);
    ASSERT_EQUAL(EXPECTED := INT#7, ACTUAL := Queue.WaitingCount);
ELSIF Cycle = 17 THEN
    ASSERT_TRUE(IN := Queue.Backlog);
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Queue.CurrentOrder);
ELSIF Cycle = 19 THEN
    ASSERT_FALSE(IN := Queue.Backlog);
    ASSERT_EQUAL(EXPECTED := DWORD#2, ACTUAL := Queue.CurrentOrder);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
