(* The classic work-order desk: one function block. A new work order is pushed on the rising edge
   of NewWorkOrder, and the newest waiting one is handed out on the rising edge of TakeNext; OSCAT's
   STACK_16 holds up to 16. *)
FUNCTION_BLOCK ClassicWorkOrderDesk
VAR_INPUT
    NewWorkOrder : BOOL;
    WorkOrderId : DWORD;
    TakeNext : BOOL;
END_VAR
VAR_OUTPUT
    CurrentWorkOrder : DWORD;
    Waiting : BOOL;
    Full : BOOL;
    Refused : BOOL;
END_VAR
VAR
    WorkStack : STACK_16;
    NewEdge : R_TRIG;
    TakeEdge : R_TRIG;
    Started : BOOL;
    WasEmpty : BOOL;
    WasFull : BOOL;
END_VAR

IF NOT Started THEN
    WorkStack(DIN := DWORD#0, E := TRUE, RD := FALSE, WD := FALSE, RST := TRUE);
    Started := TRUE;
END_IF;
NewEdge(CLK := NewWorkOrder);
TakeEdge(CLK := TakeNext);
WasEmpty := WorkStack.EMPTY;
WasFull := WorkStack.FULL;
(* STACK_16 reads before it writes: a take and a new work order in one scan hand out the newest
   waiting one and then store the new one. *)
WorkStack(DIN := WorkOrderId, E := TRUE, RD := TakeEdge.Q, WD := NewEdge.Q, RST := FALSE);
IF TakeEdge.Q THEN
    IF WasEmpty THEN
        CurrentWorkOrder := DWORD#0;
    ELSE
        CurrentWorkOrder := WorkStack.DOUT;
    END_IF;
END_IF;
IF NewEdge.Q THEN
    Refused := WasFull AND NOT TakeEdge.Q;
END_IF;
Waiting := NOT WorkStack.EMPTY;
Full := WorkStack.FULL;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Desk : ClassicWorkOrderDesk;
    NewWorkOrder : BOOL;
    WorkOrderId : DWORD;
    TakeNext : BOOL;
    CurrentWorkOrder : DWORD;
    WorkWaiting : BOOL;
END_VAR

Desk(NewWorkOrder := NewWorkOrder, WorkOrderId := WorkOrderId, TakeNext := TakeNext);
CurrentWorkOrder := Desk.CurrentWorkOrder;
WorkWaiting := Desk.Waiting;
END_PROGRAM
