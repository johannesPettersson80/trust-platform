(* The classic order queue of a production cell: one function block. Planning releases an order on
   the rising edge of ReleaseOrder, and the cell starts the oldest waiting order on the rising edge
   of StartNext; OSCAT's FIFO_16 holds up to 16. *)
FUNCTION_BLOCK ClassicOrderQueue
VAR_INPUT
    ReleaseOrder : BOOL;
    OrderId : DWORD;
    StartNext : BOOL;
END_VAR
VAR_OUTPUT
    CurrentOrder : DWORD;
    Waiting : BOOL;
    Full : BOOL;
    Refused : BOOL;
END_VAR
VAR
    Orders : FIFO_16;
    ReleaseEdge : R_TRIG;
    StartEdge : R_TRIG;
    Started : BOOL;
    WasEmpty : BOOL;
    WasFull : BOOL;
END_VAR

IF NOT Started THEN
    Orders(DIN := DWORD#0, E := TRUE, RD := FALSE, WD := FALSE, RST := TRUE);
    Started := TRUE;
END_IF;
ReleaseEdge(CLK := ReleaseOrder);
StartEdge(CLK := StartNext);
WasEmpty := Orders.EMPTY;
WasFull := Orders.FULL;
(* FIFO_16 reads before it writes: a start and a release in one scan start the oldest waiting
   order and then queue the new one. *)
Orders(DIN := OrderId, E := TRUE, RD := StartEdge.Q, WD := ReleaseEdge.Q, RST := FALSE);
IF StartEdge.Q THEN
    IF WasEmpty THEN
        CurrentOrder := DWORD#0;
    ELSE
        CurrentOrder := Orders.DOUT;
    END_IF;
END_IF;
IF ReleaseEdge.Q THEN
    Refused := WasFull AND NOT StartEdge.Q;
END_IF;
Waiting := NOT Orders.EMPTY;
Full := Orders.FULL;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Queue : ClassicOrderQueue;
    ReleaseOrder : BOOL;
    OrderId : DWORD;
    StartNext : BOOL;
    CurrentOrder : DWORD;
    OrdersWaiting : BOOL;
END_VAR

Queue(ReleaseOrder := ReleaseOrder, OrderId := OrderId, StartNext := StartNext);
CurrentOrder := Queue.CurrentOrder;
OrdersWaiting := Queue.Waiting;
END_PROGRAM
