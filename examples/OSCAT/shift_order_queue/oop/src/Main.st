(* The shift order queue: MES sends an order on the rising edge of NewOrder; the line works one
   order at a time and pulls the oldest waiting one as soon as it has none, also when its current
   order is done (rising edge of OrderDone). The queue counts the orders waiting, flags a backlog,
   and at the shift's end (rising edge of ShiftEnd) reports how many orders carry over to the next
   shift, the one in progress included. The OSCAT OOP library's DwordFifo16 holds up to 16 waiting
   orders; order number 0 means no order. *)
FUNCTION_BLOCK ShiftOrderQueue
VAR
    Orders : DwordFifo16;
    NewEdge : R_TRIG;
    DoneEdge : R_TRIG;
    ShiftEndEdge : R_TRIG;
    CurrentValue : DWORD;
    WaitingValue : INT;
    BacklogLimitValue : INT := 8;
    CarriedOverValue : INT;
    RefusedValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
VAR_INPUT
    BacklogLimit : INT;
END_VAR
Orders.Initialize();
BacklogLimitValue := BacklogLimit;
CurrentValue := DWORD#0;
WaitingValue := INT#0;
CarriedOverValue := INT#0;
RefusedValue := FALSE;
END_METHOD

METHOD PUBLIC Update
VAR_INPUT
    NewOrder : BOOL;
    OrderId : DWORD;
    OrderDone : BOOL;
    ShiftEnd : BOOL;
END_VAR
NewEdge(CLK := NewOrder);
DoneEdge(CLK := OrderDone);
ShiftEndEdge(CLK := ShiftEnd);
IF DoneEdge.Q THEN
    CurrentValue := DWORD#0;
END_IF;
IF NewEdge.Q THEN
    RefusedValue := NOT Orders.Push(Value := OrderId);
    IF NOT RefusedValue THEN
        WaitingValue := WaitingValue + INT#1;
    END_IF;
END_IF;
IF CurrentValue = DWORD#0 THEN
    IF Orders.TryPop() THEN
        CurrentValue := Orders.Value;
        WaitingValue := WaitingValue - INT#1;
    END_IF;
END_IF;
IF ShiftEndEdge.Q THEN
    CarriedOverValue := WaitingValue + BOOL_TO_INT(CurrentValue <> DWORD#0);
END_IF;
END_METHOD

PUBLIC PROPERTY CurrentOrder : DWORD
GET
    CurrentOrder := CurrentValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY WaitingCount : INT
GET
    WaitingCount := WaitingValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Backlog : BOOL
GET
    Backlog := WaitingValue >= BacklogLimitValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY CarriedOver : INT
GET
    CarriedOver := CarriedOverValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Refused : BOOL
GET
    Refused := RefusedValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The line's program: it sets the queue up in its first scan, with a backlog from 8 waiting orders,
   and passes it MES's orders and the line's signals in every scan. *)
PROGRAM Main
VAR
    Queue : ShiftOrderQueue;
    Configured : BOOL;
    NewOrder : BOOL;
    OrderId : DWORD;
    OrderDone : BOOL;
    ShiftEnd : BOOL;
    CurrentOrder : DWORD;
    OrdersWaiting : INT;
    BacklogWarning : BOOL;
END_VAR

IF NOT Configured THEN
    Queue.Initialize(BacklogLimit := INT#8);
    Configured := TRUE;
END_IF;
Queue.Update(NewOrder := NewOrder, OrderId := OrderId, OrderDone := OrderDone, ShiftEnd := ShiftEnd);
CurrentOrder := Queue.CurrentOrder;
OrdersWaiting := Queue.WaitingCount;
BacklogWarning := Queue.Backlog;
END_PROGRAM
