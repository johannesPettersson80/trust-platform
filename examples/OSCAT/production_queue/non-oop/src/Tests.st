TEST_PROGRAM ProductionQueueClassicPushesAndPopsOrderId
VAR
    OrderQueue : FIFO_16;
END_VAR

OrderQueue(DIN := DWORD#0, E := TRUE, RD := FALSE, WD := FALSE, RST := TRUE);
OrderQueue(DIN := DWORD#16#1001, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
OrderQueue(DIN := DWORD#0, E := TRUE, RD := TRUE, WD := FALSE, RST := FALSE);

ASSERT_EQUAL(EXPECTED := DWORD#16#1001, ACTUAL := OrderQueue.DOUT);
ASSERT_TRUE(IN := OrderQueue.EMPTY);
END_TEST_PROGRAM

(* The queue through a shift, one event a cycle of 100 ms: order 16#1001 is released in cycle 1
   and its button is still pressed in cycle 2, 16#1002 is released in cycle 4, and the cell starts
   orders in cycles 6, 8 and 10. The oldest starts first: 16#1001, then 16#1002, then nothing (0),
   and orders are waiting until cycle 8 and not after. Catches an order queued in every scan its
   button is held, which would start 16#1001 twice, and the newest started first. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ProductionQueueClassicStartsTheOldestOrder
VAR
    Queue : ClassicOrderQueue;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Queue(ReleaseOrder := Cycle = 1 OR Cycle = 2 OR Cycle = 4,
      OrderId := SEL(G := Cycle >= 4, IN0 := DWORD#16#1001, IN1 := DWORD#16#1002),
      StartNext := Cycle = 6 OR Cycle = 8 OR Cycle = 10);
IF Cycle = 5 THEN
    ASSERT_TRUE(IN := Queue.Waiting);
ELSIF Cycle = 6 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#1001, ACTUAL := Queue.CurrentOrder);
ELSIF Cycle = 8 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#1002, ACTUAL := Queue.CurrentOrder);
    ASSERT_FALSE(IN := Queue.Waiting);
ELSIF Cycle = 10 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#0, ACTUAL := Queue.CurrentOrder);
    ASSERT_FALSE(IN := Queue.Waiting);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
