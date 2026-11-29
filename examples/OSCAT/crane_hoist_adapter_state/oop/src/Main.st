(* Pattern role: IHoistDrive is the contract boundary for the Adapter and State example. *)
INTERFACE IHoistDrive
    PROPERTY IsRunning : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY HasFault : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY FaultCode : DWORD
    GET
    END_GET
    END_PROPERTY

    METHOD Run
    VAR_INPUT
        SpeedPct : REAL;
    END_VAR
    END_METHOD

    METHOD Stop
    END_METHOD
END_INTERFACE

(* Pattern role: AbbHoistAdapter is a concrete implementation in the Adapter and State example. *)
FUNCTION_BLOCK AbbHoistAdapter IMPLEMENTS IHoistDrive
VAR
    StatusWordValue : WORD;
    FaultRawValue : WORD;
    RunningValue : BOOL;
    FaultValue : BOOL;
END_VAR

METHOD PUBLIC ReadStatus
VAR_INPUT
    StatusWord : WORD;
    FaultRaw : WORD;
END_VAR
StatusWordValue := StatusWord;
FaultRawValue := FaultRaw;
RunningValue := (WORD_TO_DWORD(StatusWordValue) AND DWORD#16#0004) <> DWORD#0;
FaultValue := (WORD_TO_DWORD(StatusWordValue) AND DWORD#16#0008) <> DWORD#0;
END_METHOD

METHOD PUBLIC Run
VAR_INPUT
    SpeedPct : REAL;
END_VAR
RunningValue := SpeedPct <> REAL#0.0;
END_METHOD

METHOD PUBLIC Stop
RunningValue := FALSE;
END_METHOD

PUBLIC PROPERTY IsRunning : BOOL
GET
    IsRunning := RunningValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY HasFault : BOOL
GET
    HasFault := FaultValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY FaultCode : DWORD
GET
    FaultCode := DWORD#16#A0000000 OR WORD_TO_DWORD(FaultRawValue);
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Pattern role: SiemensTravelAdapter is a concrete implementation in the Adapter and State example. *)
FUNCTION_BLOCK SiemensTravelAdapter IMPLEMENTS IHoistDrive
VAR
    StatusWordValue : WORD;
    FaultRawValue : WORD;
    RunningValue : BOOL;
    FaultValue : BOOL;
END_VAR

METHOD PUBLIC ReadStatus
VAR_INPUT
    StatusWord : WORD;
    FaultRaw : WORD;
END_VAR
StatusWordValue := StatusWord;
FaultRawValue := FaultRaw;
RunningValue := (WORD_TO_DWORD(StatusWordValue) AND DWORD#16#0400) <> DWORD#0;
FaultValue := (WORD_TO_DWORD(StatusWordValue) AND DWORD#16#0008) <> DWORD#0;
END_METHOD

METHOD PUBLIC Run
VAR_INPUT
    SpeedPct : REAL;
END_VAR
RunningValue := SpeedPct <> REAL#0.0;
END_METHOD

METHOD PUBLIC Stop
RunningValue := FALSE;
END_METHOD

PUBLIC PROPERTY IsRunning : BOOL
GET
    IsRunning := RunningValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY HasFault : BOOL
GET
    HasFault := FaultValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY FaultCode : DWORD
GET
    FaultCode := DWORD#16#50000000 OR WORD_TO_DWORD(FaultRawValue);
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Pattern role: ICraneState is the contract boundary for the Adapter and State example. *)
INTERFACE ICraneState
    PROPERTY StateId : INT
    GET
    END_GET
    END_PROPERTY

    METHOD OnExecute : INT
    VAR_INPUT
        LiftCommand : BOOL;
        TravelCommand : BOOL;
        LowerCommand : BOOL;
        UpperLimit : BOOL;
        Overload : BOOL;
        DriveFault : BOOL;
        ResetCommand : BOOL;
    END_VAR
    END_METHOD
END_INTERFACE

(* Pattern role: ParkedState is a concrete implementation in the Adapter and State example. *)
FUNCTION_BLOCK ParkedState IMPLEMENTS ICraneState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    LiftCommand : BOOL;
    TravelCommand : BOOL;
    LowerCommand : BOOL;
    UpperLimit : BOOL;
    Overload : BOOL;
    DriveFault : BOOL;
    ResetCommand : BOOL;
END_VAR
IF DriveFault OR Overload THEN
    OnExecute := INT#90;
ELSIF LiftCommand AND NOT UpperLimit THEN
    OnExecute := INT#10;
ELSIF TravelCommand THEN
    OnExecute := INT#20;
ELSIF LowerCommand THEN
    OnExecute := INT#30;
ELSE
    OnExecute := INT#0;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Pattern role: LiftingState is a concrete implementation in the Adapter and State example. *)
FUNCTION_BLOCK LiftingState IMPLEMENTS ICraneState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    LiftCommand : BOOL;
    TravelCommand : BOOL;
    LowerCommand : BOOL;
    UpperLimit : BOOL;
    Overload : BOOL;
    DriveFault : BOOL;
    ResetCommand : BOOL;
END_VAR
IF DriveFault OR Overload OR UpperLimit THEN
    OnExecute := INT#90;
ELSIF NOT LiftCommand THEN
    (* Lift command released: forward to the next active command in
       a single scan rather than via Parked, so callers see one-step
       transitions when switching motions on the same instance. *)
    IF TravelCommand THEN
        OnExecute := INT#20;
    ELSIF LowerCommand THEN
        OnExecute := INT#30;
    ELSE
        OnExecute := INT#0;
    END_IF;
ELSE
    OnExecute := INT#10;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#10;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Pattern role: TravellingState is a concrete implementation in the Adapter and State example. *)
FUNCTION_BLOCK TravellingState IMPLEMENTS ICraneState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    LiftCommand : BOOL;
    TravelCommand : BOOL;
    LowerCommand : BOOL;
    UpperLimit : BOOL;
    Overload : BOOL;
    DriveFault : BOOL;
    ResetCommand : BOOL;
END_VAR
IF DriveFault OR Overload THEN
    OnExecute := INT#90;
ELSIF NOT TravelCommand THEN
    (* Travel released: forward to next active command in one scan. *)
    IF LiftCommand AND NOT UpperLimit THEN
        OnExecute := INT#10;
    ELSIF LowerCommand THEN
        OnExecute := INT#30;
    ELSE
        OnExecute := INT#0;
    END_IF;
ELSE
    OnExecute := INT#20;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#20;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Pattern role: LoweringState is a concrete implementation in the Adapter and State example. *)
FUNCTION_BLOCK LoweringState IMPLEMENTS ICraneState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    LiftCommand : BOOL;
    TravelCommand : BOOL;
    LowerCommand : BOOL;
    UpperLimit : BOOL;
    Overload : BOOL;
    DriveFault : BOOL;
    ResetCommand : BOOL;
END_VAR
IF DriveFault OR Overload THEN
    OnExecute := INT#90;
ELSIF NOT LowerCommand THEN
    (* Lower released: forward to next active command in one scan. *)
    IF LiftCommand AND NOT UpperLimit THEN
        OnExecute := INT#10;
    ELSIF TravelCommand THEN
        OnExecute := INT#20;
    ELSE
        OnExecute := INT#0;
    END_IF;
ELSE
    OnExecute := INT#30;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#30;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Pattern role: CraneFaultState is a concrete implementation in the Adapter and State example. *)
FUNCTION_BLOCK CraneFaultState IMPLEMENTS ICraneState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    LiftCommand : BOOL;
    TravelCommand : BOOL;
    LowerCommand : BOOL;
    UpperLimit : BOOL;
    Overload : BOOL;
    DriveFault : BOOL;
    ResetCommand : BOOL;
END_VAR
(* A fault holds until the operator resets it with its cause gone and no motion commanded, so the
   crane never moves again on the reset alone. *)
IF ResetCommand AND NOT DriveFault AND NOT Overload AND NOT LiftCommand AND NOT TravelCommand AND NOT LowerCommand THEN
    OnExecute := INT#0;
ELSE
    OnExecute := INT#90;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#90;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Composition role: CraneController owns the collaborating objects used by this Adapter and State example. *)
FUNCTION_BLOCK CraneController
VAR
    Hoist : AbbHoistAdapter;
    Travel : SiemensTravelAdapter;
    HoistDrive : IHoistDrive;
    TravelDrive : IHoistDrive;
    Parked : ParkedState;
    Lifting : LiftingState;
    Travelling : TravellingState;
    Lowering : LoweringState;
    Fault : CraneFaultState;
    Current : ICraneState;
    CurrentStateIdValue : INT;
    NormalizedFaultCodeValue : DWORD;
    HoistRunMeter : OntimeMeter;
END_VAR

METHOD PUBLIC Initialize
HoistDrive := Hoist;
TravelDrive := Travel;
Current := Parked;
CurrentStateIdValue := INT#0;
HoistRunMeter.Initialize();
END_METHOD

(* Each drive reports a status word and a fault code in its vendor's encoding; the adapters decode
   them. *)
METHOD PUBLIC ReadDriveStatus
VAR_INPUT
    HoistStatus : WORD;
    HoistFaultWord : WORD;
    TravelStatus : WORD;
    TravelFaultWord : WORD;
END_VAR
Hoist.ReadStatus(StatusWord := HoistStatus, FaultRaw := HoistFaultWord);
Travel.ReadStatus(StatusWord := TravelStatus, FaultRaw := TravelFaultWord);
END_METHOD

METHOD PUBLIC ResolveState : ICraneState
VAR_INPUT
    StateId : INT;
END_VAR
IF StateId = INT#10 THEN
    ResolveState := Lifting;
ELSIF StateId = INT#20 THEN
    ResolveState := Travelling;
ELSIF StateId = INT#30 THEN
    ResolveState := Lowering;
ELSIF StateId = INT#90 THEN
    ResolveState := Fault;
ELSE
    ResolveState := Parked;
END_IF;
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    LiftCommand : BOOL;
    TravelCommand : BOOL;
    LowerCommand : BOOL;
    UpperLimit : BOOL;
    Overload : BOOL;
    ResetCommand : BOOL;
END_VAR
VAR
    DriveFault : BOOL;
    NextId : INT;
END_VAR
DriveFault := HoistDrive.HasFault OR TravelDrive.HasFault;
IF HoistDrive.HasFault THEN
    NormalizedFaultCodeValue := HoistDrive.FaultCode;
ELSIF TravelDrive.HasFault THEN
    NormalizedFaultCodeValue := TravelDrive.FaultCode;
END_IF;
NextId := Current.OnExecute(LiftCommand := LiftCommand, TravelCommand := TravelCommand, LowerCommand := LowerCommand, UpperLimit := UpperLimit, Overload := Overload, DriveFault := DriveFault, ResetCommand := ResetCommand);
IF NextId <> CurrentStateIdValue THEN
    Current := ResolveState(StateId := NextId);
    CurrentStateIdValue := NextId;
END_IF;
(* One motion at a time: the drive of every other motion is stopped, also when a state hands over
   to the next motion in one scan. Lowering runs the hoist with a negative speed. *)
IF CurrentStateIdValue = INT#10 THEN
    HoistDrive.Run(SpeedPct := REAL#40.0);
    TravelDrive.Stop();
ELSIF CurrentStateIdValue = INT#20 THEN
    HoistDrive.Stop();
    TravelDrive.Run(SpeedPct := REAL#35.0);
ELSIF CurrentStateIdValue = INT#30 THEN
    HoistDrive.Run(SpeedPct := REAL#-40.0);
    TravelDrive.Stop();
ELSE
    HoistDrive.Stop();
    TravelDrive.Stop();
END_IF;
HoistRunMeter.Update(Input := CurrentStateIdValue = INT#10 OR CurrentStateIdValue = INT#30);
Update := CurrentStateIdValue;
END_METHOD

PUBLIC PROPERTY CurrentStateId : INT
GET
    CurrentStateId := CurrentStateIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY NormalizedFaultCode : DWORD
GET
    NormalizedFaultCode := NormalizedFaultCodeValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY HoistRunning : BOOL
GET
    HoistRunning := HoistDrive.IsRunning;
END_GET
END_PROPERTY

(* The seconds the hoist has lifted or lowered, counted by the OSCAT OOP library's OntimeMeter, for
   the crane's record of use. *)
PUBLIC PROPERTY HoistRunSeconds : UDINT
GET
    HoistRunSeconds := HoistRunMeter.Seconds;
END_GET
END_PROPERTY

(* How often the hoist has started. *)
PUBLIC PROPERTY HoistStarts : UDINT
GET
    HoistStarts := HoistRunMeter.Cycles;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The crane program: it sets the controller up in its first scan, reads both drives' status and
   fault words, runs the state machine and switches one contactor output per motion. *)
PROGRAM Main
VAR
    Crane : CraneController;
    Configured : BOOL;
    LiftCommand : BOOL;
    TravelCommand : BOOL;
    LowerCommand : BOOL;
    UpperLimit : BOOL;
    Overload : BOOL;
    ResetCommand : BOOL;
    HoistStatusWord : WORD;
    HoistFaultWord : WORD;
    TravelStatusWord : WORD;
    TravelFaultWord : WORD;
    HoistUpOut : BOOL;
    HoistDownOut : BOOL;
    TravelEnableOut : BOOL;
    AlarmOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    CurrentStateId : INT;
    NormalizedFaultCode : DWORD;
    HoistRunning : BOOL;
END_VAR

IF NOT Configured THEN
    Crane.Initialize();
    Configured := TRUE;
END_IF;
Crane.ReadDriveStatus(HoistStatus := HoistStatusWord, HoistFaultWord := HoistFaultWord, TravelStatus := TravelStatusWord, TravelFaultWord := TravelFaultWord);
Crane.Update(LiftCommand := LiftCommand, TravelCommand := TravelCommand, LowerCommand := LowerCommand, UpperLimit := UpperLimit, Overload := Overload, ResetCommand := ResetCommand);
HoistUpOut := Crane.CurrentStateId = INT#10;
HoistDownOut := Crane.CurrentStateId = INT#30;
TravelEnableOut := Crane.CurrentStateId = INT#20;
AlarmOut := Crane.CurrentStateId = INT#90;
CurrentStateId := Crane.CurrentStateId;
NormalizedFaultCode := Crane.NormalizedFaultCode;
HoistRunning := Crane.HoistRunning;
END_PROGRAM
