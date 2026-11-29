(* A finished batch's measurements, which the chain passes from handler to handler. *)
TYPE WasherQualityEvent :
STRUCT
    SoilLevel : REAL;
    Conductivity : REAL;
    RinseConductivity : REAL;
    OperatorAvailable : BOOL;
END_STRUCT
END_TYPE

(* Chain of responsibility: a handler either takes the batch and answers with its own number, or
   passes the batch on to the next handler. *)
INTERFACE IWasherQualityHandler
    PROPERTY HandlerId : INT
    GET
    END_GET
    END_PROPERTY
    METHOD SetNext
    VAR_INPUT
        NextHandler : IWasherQualityHandler;
    END_VAR
    END_METHOD
    METHOD Handle : INT
    VAR_INPUT
        Event : WasherQualityEvent;
    END_VAR
    END_METHOD
END_INTERFACE

(* Takes a clean batch, soil at most 70 % and rinse water at most 1.5 mS/cm: released, 1. *)
FUNCTION_BLOCK ReleaseBatchHandler IMPLEMENTS IWasherQualityHandler
VAR
    Next : IWasherQualityHandler;
END_VAR

METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IWasherQualityHandler;
END_VAR
Next := NextHandler;
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : WasherQualityEvent;
END_VAR
IF Event.SoilLevel <= REAL#70.0 AND Event.RinseConductivity <= REAL#1.5 THEN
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

(* Takes heavy soil, above 70 %, with weak detergent, below 3 mS/cm: washed again with a dose, 2. *)
FUNCTION_BLOCK AutoDoseHandler IMPLEMENTS IWasherQualityHandler
VAR
    Next : IWasherQualityHandler;
END_VAR

METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IWasherQualityHandler;
END_VAR
Next := NextHandler;
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : WasherQualityEvent;
END_VAR
IF Event.SoilLevel > REAL#70.0 AND Event.Conductivity < REAL#3.0 THEN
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

(* Takes a dirty rinse, above 1.5 mS/cm: an extended rinse, 3. *)
FUNCTION_BLOCK ExtendRinseHandler IMPLEMENTS IWasherQualityHandler
VAR
    Next : IWasherQualityHandler;
END_VAR

METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IWasherQualityHandler;
END_VAR
Next := NextHandler;
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : WasherQualityEvent;
END_VAR
IF Event.RinseConductivity > REAL#1.5 THEN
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

(* Takes what the automatics cannot fix while an operator is available: held for the operator, 4. *)
FUNCTION_BLOCK OperatorHoldHandler IMPLEMENTS IWasherQualityHandler
VAR
    Next : IWasherQualityHandler;
END_VAR

METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IWasherQualityHandler;
END_VAR
Next := NextHandler;
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : WasherQualityEvent;
END_VAR
IF Event.OperatorAvailable THEN
    Handle := HandlerId;
ELSE
    Handle := Next.Handle(Event := Event);
END_IF;
END_METHOD

PUBLIC PROPERTY HandlerId : INT
GET
    HandlerId := INT#4;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The end of the chain takes every batch it gets: rejected, 5. *)
FUNCTION_BLOCK RejectBatchHandler IMPLEMENTS IWasherQualityHandler
METHOD PUBLIC SetNext
VAR_INPUT
    NextHandler : IWasherQualityHandler;
END_VAR
END_METHOD

METHOD PUBLIC Handle : INT
VAR_INPUT
    Event : WasherQualityEvent;
END_VAR
Handle := HandlerId;
END_METHOD

PUBLIC PROPERTY HandlerId : INT
GET
    HandlerId := INT#5;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The washer's quality decision: when a batch is done, on the rising edge of BatchDone, the chain
   decides once what happens to it, and the decision holds until the next batch. The OSCAT OOP
   library's DwordCounter counts each decision, one per batch. *)
FUNCTION_BLOCK TunnelWasherQualityController
VAR
    Release : ReleaseBatchHandler;
    AutoDose : AutoDoseHandler;
    ExtendRinse : ExtendRinseHandler;
    OperatorHold : OperatorHoldHandler;
    RejectBatch : RejectBatchHandler;
    Chain : IWasherQualityHandler;
    BatchEdge : R_TRIG;
    Counters : ARRAY[1..5] OF DwordCounter;
    DecisionValue : INT;
END_VAR

METHOD PUBLIC Initialize
VAR
    Index : INT;
END_VAR
Release.SetNext(NextHandler := AutoDose);
AutoDose.SetNext(NextHandler := ExtendRinse);
ExtendRinse.SetNext(NextHandler := OperatorHold);
OperatorHold.SetNext(NextHandler := RejectBatch);
Chain := Release;
FOR Index := INT#1 TO INT#5 DO
    Counters[Index].Initialize();
    Counters[Index].Configure(StepSize := DWORD#1, MaxValue := DWORD#16#FFFFFFFF);
END_FOR;
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    BatchDone : BOOL;
    SoilLevel : REAL;
    Conductivity : REAL;
    RinseConductivity : REAL;
    OperatorAvailable : BOOL;
END_VAR
VAR
    Event : WasherQualityEvent;
    Index : INT;
END_VAR
BatchEdge(CLK := BatchDone);
IF BatchEdge.Q THEN
    Event.SoilLevel := SoilLevel;
    Event.Conductivity := Conductivity;
    Event.RinseConductivity := RinseConductivity;
    Event.OperatorAvailable := OperatorAvailable;
    DecisionValue := Chain.Handle(Event := Event);
END_IF;
FOR Index := INT#1 TO INT#5 DO
    Counters[Index].Update(Up := BatchEdge.Q AND Index = DecisionValue, Down := FALSE);
END_FOR;
Update := DecisionValue;
END_METHOD

METHOD PUBLIC DecisionCount : DWORD
VAR_INPUT
    Decision : INT;
END_VAR
DecisionCount := DWORD#0;
IF Decision >= INT#1 AND Decision <= INT#5 THEN
    DecisionCount := Counters[Decision].Count;
END_IF;
END_METHOD

PUBLIC PROPERTY Decision : INT
GET
    Decision := DecisionValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The washer's program: it builds the chain in its first scan and passes it the batch signal and
   the measurements in every scan; the detergent and rinse conductivities come in tenths of a
   mS/cm. Each decision has its own output. *)
PROGRAM Main
VAR
    Washer : TunnelWasherQualityController;
    Configured : BOOL;
    BatchDone : BOOL;
    SoilLevelRaw : INT;
    ConductivityRaw : INT;
    RinseConductivityRaw : INT;
    OperatorAvailable : BOOL;
    ReleaseOut : BOOL;
    DosePumpOut : BOOL;
    RinseOut : BOOL;
    HoldOut : BOOL;
    RejectOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    Decision : INT;
END_VAR

IF NOT Configured THEN
    Washer.Initialize();
    Configured := TRUE;
END_IF;
Washer.Update(BatchDone := BatchDone, SoilLevel := INT_TO_REAL(SoilLevelRaw), Conductivity := INT_TO_REAL(ConductivityRaw) / REAL#10.0,
              RinseConductivity := INT_TO_REAL(RinseConductivityRaw) / REAL#10.0, OperatorAvailable := OperatorAvailable);
ReleaseOut := Washer.Decision = INT#1;
DosePumpOut := Washer.Decision = INT#2;
RinseOut := Washer.Decision = INT#3;
HoldOut := Washer.Decision = INT#4;
RejectOut := Washer.Decision = INT#5;
Decision := Washer.Decision;
END_PROGRAM
