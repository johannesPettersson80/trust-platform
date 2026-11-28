(* The work-order desk: a new work order is pushed on the rising edge of NewWorkOrder, and the
   newest waiting one is handed out on the rising edge of TakeNext. The OSCAT OOP library's
   DwordStack16 holds up to 16 and refuses a 17th. *)
FUNCTION_BLOCK WorkOrderDesk
VAR
    WorkStack : DwordStack16;
    NewEdge : R_TRIG;
    TakeEdge : R_TRIG;
    CurrentValue : DWORD;
    RefusedValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
WorkStack.Initialize();
CurrentValue := DWORD#0;
RefusedValue := FALSE;
END_METHOD

(* A take comes before a new work order in the same scan, as with the classic STACK_16. *)
METHOD PUBLIC Update
VAR_INPUT
    NewWorkOrder : BOOL;
    WorkOrderId : DWORD;
    TakeNext : BOOL;
END_VAR
NewEdge(CLK := NewWorkOrder);
TakeEdge(CLK := TakeNext);
IF TakeEdge.Q THEN
    IF WorkStack.TryPop() THEN
        CurrentValue := WorkStack.Value;
    ELSE
        CurrentValue := DWORD#0;
    END_IF;
END_IF;
IF NewEdge.Q THEN
    RefusedValue := NOT WorkStack.Push(Value := WorkOrderId);
END_IF;
END_METHOD

PUBLIC PROPERTY CurrentWorkOrder : DWORD
GET
    CurrentWorkOrder := CurrentValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Waiting : BOOL
GET
    Waiting := NOT WorkStack.Empty;
END_GET
END_PROPERTY

PUBLIC PROPERTY Full : BOOL
GET
    Full := WorkStack.Full;
END_GET
END_PROPERTY

PUBLIC PROPERTY Refused : BOOL
GET
    Refused := RefusedValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The maintenance program: it sets the desk up in its first scan and passes it the buttons in
   every scan. *)
PROGRAM Main
VAR
    Desk : WorkOrderDesk;
    Configured : BOOL;
    NewWorkOrder : BOOL;
    WorkOrderId : DWORD;
    TakeNext : BOOL;
    CurrentWorkOrder : DWORD;
    WorkWaiting : BOOL;
END_VAR

IF NOT Configured THEN
    Desk.Initialize();
    Configured := TRUE;
END_IF;
Desk.Update(NewWorkOrder := NewWorkOrder, WorkOrderId := WorkOrderId, TakeNext := TakeNext);
CurrentWorkOrder := Desk.CurrentWorkOrder;
WorkWaiting := Desk.Waiting;
END_PROGRAM
