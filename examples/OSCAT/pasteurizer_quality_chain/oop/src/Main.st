(* What one run of the template decides: forward or divert, the alarm, and the recipe's numbers. *)
TYPE PasteurizerResult :
STRUCT
    Forward : BOOL;
    Divert : BOOL;
    Alarm : BOOL;
    RequiredTemperature : REAL;
    RequiredHoldSeconds : INT;
    MaxFlowLpm : REAL;
END_STRUCT
END_TYPE

(* A divert, as the escalation chain sees it. *)
TYPE QualityAlarmEvent :
STRUCT
    TemperatureC : REAL;
    FlowRateLpm : REAL;
    RequiredTemperatureC : REAL;
    MaxFlowLpm : REAL;
    OperatorAck : BOOL;
    SupervisorOnline : BOOL;
END_STRUCT
END_TYPE

(* Chain of responsibility: a handler either takes a divert and answers with its own number, or
   passes it on to the next handler. *)
INTERFACE IQualityAlarmHandler
    METHOD SetNext
    VAR_INPUT
        NextHandler : IQualityAlarmHandler;
    END_VAR
    END_METHOD
    METHOD Handle : INT
    VAR_INPUT
        Event : QualityAlarmEvent;
    END_VAR
    END_METHOD
    PROPERTY HandlerId : INT
    GET
    END_GET
    END_PROPERTY
END_INTERFACE

(* Template method: the flow diversion of an HTST pasteurizer, the same for every product. The
   holding tube holds 50 l, so the most flow that still gives the recipe's hold is 50 l * 60 s/min
   divided by the hold in seconds. The product goes forward only when the temperature at the tube's
   end has been at least the recipe's, and the flow at most its limit, for the whole hold time;
   otherwise it is diverted back to the balance tank, at once. A divert while product flows is an
   alarm. Each product's subclass gives its temperature and hold. *)
FUNCTION_BLOCK BasePasteurizerTemplate
VAR
    InSpec : TON;
    LastResult : PasteurizerResult;
END_VAR

METHOD PUBLIC RequiredTemperature : REAL
RequiredTemperature := REAL#72.0;
END_METHOD

METHOD PUBLIC RequiredHoldSeconds : INT
RequiredHoldSeconds := INT#15;
END_METHOD

METHOD PUBLIC Heat : BOOL
VAR_INPUT
    ProductTemp : REAL;
END_VAR
Heat := ProductTemp >= RequiredTemperature();
END_METHOD

METHOD PUBLIC Hold : BOOL
VAR_INPUT
    FlowLpm : REAL;
END_VAR
Hold := FlowLpm <= MaxFlowLpm();
END_METHOD

METHOD PUBLIC MaxFlowLpm : REAL
MaxFlowLpm := REAL#3000.0 / INT_TO_REAL(RequiredHoldSeconds());
END_METHOD

METHOD PUBLIC RunTemplate : PasteurizerResult
VAR_INPUT
    ProductTemp : REAL;
    FlowLpm : REAL;
END_VAR
LastResult.RequiredTemperature := RequiredTemperature();
LastResult.RequiredHoldSeconds := RequiredHoldSeconds();
LastResult.MaxFlowLpm := MaxFlowLpm();
InSpec(IN := Heat(ProductTemp := ProductTemp) AND Hold(FlowLpm := FlowLpm),
       PT := DWORD_TO_TIME(UDINT_TO_DWORD(INT_TO_UDINT(RequiredHoldSeconds()) * UDINT#1000)));
LastResult.Forward := InSpec.Q;
LastResult.Divert := NOT InSpec.Q;
LastResult.Alarm := LastResult.Divert AND FlowLpm > REAL#0.0;
RunTemplate := LastResult;
END_METHOD
END_FUNCTION_BLOCK

(* Milk: 72.0 °C for 15 s, so at most 200 l/min through the tube. *)
FUNCTION_BLOCK MilkPasteurizer EXTENDS BasePasteurizerTemplate
METHOD PUBLIC OVERRIDE RequiredTemperature : REAL
RequiredTemperature := REAL#72.0;
END_METHOD

METHOD PUBLIC OVERRIDE RequiredHoldSeconds : INT
RequiredHoldSeconds := INT#15;
END_METHOD
END_FUNCTION_BLOCK

(* Cream: 75.0 °C for 20 s, so at most 150 l/min through the tube. *)
FUNCTION_BLOCK CreamPasteurizer EXTENDS BasePasteurizerTemplate
METHOD PUBLIC OVERRIDE RequiredTemperature : REAL
RequiredTemperature := REAL#75.0;
END_METHOD

METHOD PUBLIC OVERRIDE RequiredHoldSeconds : INT
RequiredHoldSeconds := INT#20;
END_METHOD
END_FUNCTION_BLOCK

(* Takes a divert the heating will recover from by itself: the temperature less than 1 K short and
   the flow within its limit (1). *)
FUNCTION_BLOCK LocalRecoveryHandler IMPLEMENTS IQualityAlarmHandler
VAR
    Next : IQualityAlarmHandler;
END_VAR

METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IQualityAlarmHandler;
END_VAR
Next := NextHandler;
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : QualityAlarmEvent;
END_VAR
IF Event.TemperatureC >= Event.RequiredTemperatureC - REAL#1.0 AND Event.FlowRateLpm <= Event.MaxFlowLpm THEN
    Handle := HandlerId;
ELSE
    Handle := Next.Handle(Event := Event);
END_IF;
END_METHOD

PUBLIC PROPERTY HandlerId : INT
GET
    HandlerId := INT#1;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Takes a divert an operator has acknowledged (2). *)
FUNCTION_BLOCK OperatorAcknowledgeHandler IMPLEMENTS IQualityAlarmHandler
VAR
    Next : IQualityAlarmHandler;
END_VAR

METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IQualityAlarmHandler;
END_VAR
Next := NextHandler;
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : QualityAlarmEvent;
END_VAR
IF Event.OperatorAck THEN
    Handle := HandlerId;
ELSE
    Handle := Next.Handle(Event := Event);
END_IF;
END_METHOD

PUBLIC PROPERTY HandlerId : INT
GET
    HandlerId := INT#2;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Takes a divert while a supervisor is online to decide (3). *)
FUNCTION_BLOCK SupervisorEscalateHandler IMPLEMENTS IQualityAlarmHandler
VAR
    Next : IQualityAlarmHandler;
END_VAR

METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IQualityAlarmHandler;
END_VAR
Next := NextHandler;
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : QualityAlarmEvent;
END_VAR
IF Event.SupervisorOnline THEN
    Handle := HandlerId;
ELSE
    Handle := Next.Handle(Event := Event);
END_IF;
END_METHOD

PUBLIC PROPERTY HandlerId : INT
GET
    HandlerId := INT#3;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The end of the chain takes every divert it gets: the batch is aborted (4). *)
FUNCTION_BLOCK BatchAbortHandler IMPLEMENTS IQualityAlarmHandler
METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IQualityAlarmHandler;
END_VAR
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : QualityAlarmEvent;
END_VAR
Handle := HandlerId;
END_METHOD

PUBLIC PROPERTY HandlerId : INT
GET
    HandlerId := INT#4;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The pasteurizer: both products' templates run in every scan, each with its own hold, and the
   recipe picks whose decision goes to the valve. Each new divert while product flows goes once
   through the escalation chain, and its handler holds until the next divert. *)
FUNCTION_BLOCK PasteurizerController
VAR
    Milk : MilkPasteurizer;
    Cream : CreamPasteurizer;
    Local : LocalRecoveryHandler;
    Operator : OperatorAcknowledgeHandler;
    Supervisor : SupervisorEscalateHandler;
    Abort : BatchAbortHandler;
    AlarmChain : IQualityAlarmHandler;
    NewDivert : R_TRIG;
    LastResultValue : PasteurizerResult;
    LastHandlerIdValue : INT;
END_VAR

METHOD PUBLIC Initialize
Local.SetNext(NextHandler := Operator);
Operator.SetNext(NextHandler := Supervisor);
Supervisor.SetNext(NextHandler := Abort);
AlarmChain := Local;
END_METHOD

METHOD PUBLIC Update : PasteurizerResult
VAR_INPUT
    RecipeId : INT;
    ProductTemp : REAL;
    FlowLpm : REAL;
    OperatorAck : BOOL;
    SupervisorOnline : BOOL;
END_VAR
VAR
    MilkResult : PasteurizerResult;
    CreamResult : PasteurizerResult;
    Event : QualityAlarmEvent;
END_VAR
MilkResult := Milk.RunTemplate(ProductTemp := ProductTemp, FlowLpm := FlowLpm);
CreamResult := Cream.RunTemplate(ProductTemp := ProductTemp, FlowLpm := FlowLpm);
IF RecipeId = INT#2 THEN
    LastResultValue := CreamResult;
ELSE
    LastResultValue := MilkResult;
END_IF;
NewDivert(CLK := LastResultValue.Alarm);
IF NewDivert.Q THEN
    Event.TemperatureC := ProductTemp;
    Event.FlowRateLpm := FlowLpm;
    Event.RequiredTemperatureC := LastResultValue.RequiredTemperature;
    Event.MaxFlowLpm := LastResultValue.MaxFlowLpm;
    Event.OperatorAck := OperatorAck;
    Event.SupervisorOnline := SupervisorOnline;
    LastHandlerIdValue := AlarmChain.Handle(Event := Event);
END_IF;
Update := LastResultValue;
END_METHOD

PUBLIC PROPERTY LastHandlerId : INT
GET
    LastHandlerId := LastHandlerIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY BatchAborted : BOOL
GET
    BatchAborted := LastHandlerIdValue = INT#4;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The pasteurizer's program: it builds the chain in its first scan and passes the recipe, the
   temperature at the tube's end, in tenths of a degree, and the flow, in litres a minute, in every
   scan; the forward and divert valves and the alarm go out. *)
PROGRAM Main
VAR
    Pasteurizer : PasteurizerController;
    Configured : BOOL;
    RecipeId : INT;
    ProductTempRaw : INT;
    FlowRateRaw : INT;
    OperatorAck : BOOL;
    SupervisorOnline : BOOL;
    Result : PasteurizerResult;
    ForwardValveOut : BOOL;
    DivertValveOut : BOOL;
    AlarmOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    BatchAborted : BOOL;
    LastHandlerId : INT;
    RequiredTemperature : REAL;
END_VAR

IF NOT Configured THEN
    Pasteurizer.Initialize();
    Configured := TRUE;
END_IF;
Result := Pasteurizer.Update(RecipeId := RecipeId, ProductTemp := INT_TO_REAL(ProductTempRaw) / REAL#10.0,
                             FlowLpm := INT_TO_REAL(FlowRateRaw), OperatorAck := OperatorAck,
                             SupervisorOnline := SupervisorOnline);
ForwardValveOut := Result.Forward;
DivertValveOut := Result.Divert;
AlarmOut := Result.Alarm;
BatchAborted := Pasteurizer.BatchAborted;
LastHandlerId := Pasteurizer.LastHandlerId;
RequiredTemperature := Result.RequiredTemperature;
END_PROGRAM
