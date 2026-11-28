(* The classic shift order queue: one function block. MES sends an order on the rising edge of
   NewOrder; the line works one order at a time and pulls the oldest waiting one as soon as it has
   none, also when its current order is done (rising edge of OrderDone). The queue counts the orders
   waiting, flags a backlog, and at the shift's end (rising edge of ShiftEnd) reports how many
   orders carry over to the next shift, the one in progress included. OSCAT's FIFO_16 holds up to
   16 waiting orders; order number 0 means no order. *)
FUNCTION_BLOCK ClassicShiftOrderQueue
VAR_INPUT
    NewOrder : BOOL;
    OrderId : DWORD;
    OrderDone : BOOL;
    ShiftEnd : BOOL;
    BacklogLimit : INT := 8;
END_VAR
VAR_OUTPUT
    CurrentOrder : DWORD;
    WaitingCount : INT;
    Backlog : BOOL;
    CarriedOver : INT;
    Refused : BOOL;
END_VAR
VAR
    Orders : FIFO_16;
    NewEdge : R_TRIG;
    DoneEdge : R_TRIG;
    ShiftEndEdge : R_TRIG;
    Started : BOOL;
END_VAR

IF NOT Started THEN
    Orders(DIN := DWORD#0, E := TRUE, RD := FALSE, WD := FALSE, RST := TRUE);
    Started := TRUE;
END_IF;
NewEdge(CLK := NewOrder);
DoneEdge(CLK := OrderDone);
ShiftEndEdge(CLK := ShiftEnd);
IF DoneEdge.Q THEN
    CurrentOrder := DWORD#0;
END_IF;
IF NewEdge.Q THEN
    Refused := Orders.FULL;
    IF NOT Orders.FULL THEN
        Orders(DIN := OrderId, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
        WaitingCount := WaitingCount + 1;
    END_IF;
END_IF;
IF CurrentOrder = DWORD#0 AND NOT Orders.EMPTY THEN
    Orders(DIN := DWORD#0, E := TRUE, RD := TRUE, WD := FALSE, RST := FALSE);
    CurrentOrder := Orders.DOUT;
    WaitingCount := WaitingCount - 1;
END_IF;
IF ShiftEndEdge.Q THEN
    CarriedOver := WaitingCount + BOOL_TO_INT(CurrentOrder <> DWORD#0);
END_IF;
Backlog := WaitingCount >= BacklogLimit;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Queue : ClassicShiftOrderQueue;
    NewOrder : BOOL;
    OrderId : DWORD;
    OrderDone : BOOL;
    ShiftEnd : BOOL;
    CurrentOrder : DWORD;
    OrdersWaiting : INT;
    BacklogWarning : BOOL;
END_VAR

Queue(NewOrder := NewOrder, OrderId := OrderId, OrderDone := OrderDone, ShiftEnd := ShiftEnd);
CurrentOrder := Queue.CurrentOrder;
OrdersWaiting := Queue.WaitingCount;
BacklogWarning := Queue.Backlog;
END_PROGRAM
