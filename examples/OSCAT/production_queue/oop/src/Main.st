(* The order queue of a production cell: planning releases an order on the rising edge of
   ReleaseOrder, and the cell starts the oldest waiting order on the rising edge of StartNext. The
   OSCAT OOP library's DwordFifo16 holds up to 16 and refuses a 17th. *)
FUNCTION_BLOCK OrderQueue
VAR
    Orders : DwordFifo16;
    ReleaseEdge : R_TRIG;
    StartEdge : R_TRIG;
    CurrentValue : DWORD;
    RefusedValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
Orders.Initialize();
CurrentValue := DWORD#0;
RefusedValue := FALSE;
END_METHOD

(* A start comes before a release in the same scan, as with the classic FIFO_16. *)
METHOD PUBLIC Update
VAR_INPUT
    ReleaseOrder : BOOL;
    OrderId : DWORD;
    StartNext : BOOL;
END_VAR
ReleaseEdge(CLK := ReleaseOrder);
StartEdge(CLK := StartNext);
IF StartEdge.Q THEN
    IF Orders.TryPop() THEN
        CurrentValue := Orders.Value;
    ELSE
        CurrentValue := DWORD#0; (* nothing waiting *)
    END_IF;
END_IF;
IF ReleaseEdge.Q THEN
    RefusedValue := NOT Orders.Push(Value := OrderId);
END_IF;
END_METHOD

PUBLIC PROPERTY CurrentOrder : DWORD
GET
    CurrentOrder := CurrentValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Waiting : BOOL
GET
    Waiting := NOT Orders.Empty;
END_GET
END_PROPERTY

PUBLIC PROPERTY Full : BOOL
GET
    Full := Orders.Full;
END_GET
END_PROPERTY

PUBLIC PROPERTY Refused : BOOL
GET
    Refused := RefusedValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The cell's program: it sets the queue up in its first scan and passes it the buttons in every
   scan. *)
PROGRAM Main
VAR
    Queue : OrderQueue;
    Configured : BOOL;
    ReleaseOrder : BOOL;
    OrderId : DWORD;
    StartNext : BOOL;
    CurrentOrder : DWORD;
    OrdersWaiting : BOOL;
END_VAR

IF NOT Configured THEN
    Queue.Initialize();
    Configured := TRUE;
END_IF;
Queue.Update(ReleaseOrder := ReleaseOrder, OrderId := OrderId, StartNext := StartNext);
CurrentOrder := Queue.CurrentOrder;
OrdersWaiting := Queue.Waiting;
END_PROGRAM
