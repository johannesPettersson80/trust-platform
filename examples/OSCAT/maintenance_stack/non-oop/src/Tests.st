TEST_PROGRAM MaintenanceStackClassicReturnsNewestWorkOrderFirst
VAR
    WorkStack : STACK_16;
END_VAR

WorkStack(DIN := DWORD#0, E := TRUE, RD := FALSE, WD := FALSE, RST := TRUE);
WorkStack(DIN := DWORD#16#2001, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
WorkStack(DIN := DWORD#16#2002, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
WorkStack(DIN := DWORD#0, E := TRUE, RD := TRUE, WD := FALSE, RST := FALSE);

ASSERT_EQUAL(EXPECTED := DWORD#16#2002, ACTUAL := WorkStack.DOUT);
END_TEST_PROGRAM

(* The desk through a shift, one event a cycle of 100 ms: work order 16#2001 arrives in cycle 1
   and its button is still pressed in cycle 2, 16#2002 arrives in cycle 4, and the technician takes
   work in cycles 6, 8 and 10. The newest is handed out first: 16#2002, then 16#2001, then nothing
   (0), and work is waiting until cycle 8 and not after. Catches a work order pushed in every scan
   its button is held, which would leave a second 16#2001 waiting, and the oldest handed out
   first. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM MaintenanceStackClassicHandsOutTheNewestWorkOrder
VAR
    Desk : ClassicWorkOrderDesk;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Desk(NewWorkOrder := Cycle = 1 OR Cycle = 2 OR Cycle = 4,
     WorkOrderId := SEL(G := Cycle >= 4, IN0 := DWORD#16#2001, IN1 := DWORD#16#2002),
     TakeNext := Cycle = 6 OR Cycle = 8 OR Cycle = 10);
IF Cycle = 5 THEN
    ASSERT_TRUE(IN := Desk.Waiting);
ELSIF Cycle = 6 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#2002, ACTUAL := Desk.CurrentWorkOrder);
ELSIF Cycle = 8 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#2001, ACTUAL := Desk.CurrentWorkOrder);
    ASSERT_FALSE(IN := Desk.Waiting);
ELSIF Cycle = 10 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#0, ACTUAL := Desk.CurrentWorkOrder);
    ASSERT_FALSE(IN := Desk.Waiting);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
