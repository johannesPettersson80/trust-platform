(* A separator drive as the separator sees it: whether it runs, whether the bowl is at speed, whether
   it has a fault and which, and a run command. Each maker's adapter reads its own status word into
   these answers, so that the separator never sees a maker's bits. *)
INTERFACE ISeparatorDrive
    PROPERTY IsRunning : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY IsAtSpeed : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY HasFault : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY BowlSpeedRpm : REAL
    GET
    END_GET
    END_PROPERTY

    PROPERTY VibrationMmS : REAL
    GET
    END_GET
    END_PROPERTY

    PROPERTY FaultCode : DWORD
    GET
    END_GET
    END_PROPERTY

    PROPERTY VendorTag : DWORD
    GET
    END_GET
    END_PROPERTY

    PROPERTY RunCommand : BOOL
    GET
    END_GET
    END_PROPERTY

    METHOD Decode
    VAR_INPUT
        StatusWord : WORD;
        SpeedFeedbackRpm : REAL;
        VibrationMmSRaw : REAL;
        FaultRaw : WORD;
    END_VAR
    END_METHOD

    METHOD Run
    END_METHOD

    METHOD Stop
    END_METHOD
END_INTERFACE

(* The adapter of an ABB drive, whose status word follows the ABB Drives profile: bit 2, RDY_REF, is
   running and bit 3, TRIPPED, a fault. Its faults carry the tag 16#D0000000 with ABB's fault code. *)
FUNCTION_BLOCK AbbSeparatorDriveAdapter IMPLEMENTS ISeparatorDrive
VAR CONSTANT
    RDY_REF : WORD := WORD#16#0004;
    TRIPPED : WORD := WORD#16#0008;
END_VAR
VAR
    RunningValue : BOOL;
    DriveFaultValue : BOOL;
    BowlSpeedRpmValue : REAL;
    VibrationMmSValue : REAL;
    FaultRawValue : WORD;
    RunCommandValue : BOOL;
END_VAR

METHOD PUBLIC Decode
VAR_INPUT
    StatusWord : WORD;
    SpeedFeedbackRpm : REAL;
    VibrationMmSRaw : REAL;
    FaultRaw : WORD;
END_VAR
RunningValue := (StatusWord AND RDY_REF) <> WORD#0;
DriveFaultValue := (StatusWord AND TRIPPED) <> WORD#0;
BowlSpeedRpmValue := SpeedFeedbackRpm;
VibrationMmSValue := VibrationMmSRaw;
FaultRawValue := FaultRaw;
END_METHOD

(* A run command goes to the drive; whether the drive runs, only its status word says. *)
METHOD PUBLIC Run
RunCommandValue := TRUE;
END_METHOD

METHOD PUBLIC Stop
RunCommandValue := FALSE;
END_METHOD

PUBLIC PROPERTY IsRunning : BOOL
GET
    IsRunning := RunningValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY IsAtSpeed : BOOL
GET
    (* The bowl is at speed while the drive runs and the speed sensor reads at least 6000 rpm. *)
    IsAtSpeed := RunningValue AND (BowlSpeedRpmValue >= REAL#6000.0);
END_GET
END_PROPERTY

PUBLIC PROPERTY HasFault : BOOL
GET
    (* A drive fault, or a vibration above 8 mm/s, the skid's illustrative limit. *)
    HasFault := DriveFaultValue OR (VibrationMmSValue > REAL#8.0);
END_GET
END_PROPERTY

PUBLIC PROPERTY BowlSpeedRpm : REAL
GET
    BowlSpeedRpm := BowlSpeedRpmValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY VibrationMmS : REAL
GET
    VibrationMmS := VibrationMmSValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY FaultCode : DWORD
GET
    IF DriveFaultValue THEN
        FaultCode := DWORD#16#D0000000 OR WORD_TO_DWORD(FaultRawValue);
    ELSE
        FaultCode := DWORD#16#D0000000 OR DWORD#16#F1;
    END_IF;
END_GET
END_PROPERTY

PUBLIC PROPERTY VendorTag : DWORD
GET
    VendorTag := DWORD#16#D0000000;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunCommand : BOOL
GET
    RunCommand := RunCommandValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The adapter of a Siemens drive, whose status word is the PROFIdrive ZSW1: bit 2 is operation
   enabled, running, and bit 3 fault present; bit 10 only says that a comparison speed is reached.
   Its faults carry the tag 16#50000000 with the drive's fault number. *)
FUNCTION_BLOCK SiemensSeparatorDriveAdapter IMPLEMENTS ISeparatorDrive
VAR CONSTANT
    ZSW1_OPERATION_ENABLED : WORD := WORD#16#0004;
    ZSW1_FAULT_PRESENT : WORD := WORD#16#0008;
END_VAR
VAR
    RunningValue : BOOL;
    DriveFaultValue : BOOL;
    BowlSpeedRpmValue : REAL;
    VibrationMmSValue : REAL;
    FaultRawValue : WORD;
    RunCommandValue : BOOL;
END_VAR

METHOD PUBLIC Decode
VAR_INPUT
    StatusWord : WORD;
    SpeedFeedbackRpm : REAL;
    VibrationMmSRaw : REAL;
    FaultRaw : WORD;
END_VAR
RunningValue := (StatusWord AND ZSW1_OPERATION_ENABLED) <> WORD#0;
DriveFaultValue := (StatusWord AND ZSW1_FAULT_PRESENT) <> WORD#0;
BowlSpeedRpmValue := SpeedFeedbackRpm;
VibrationMmSValue := VibrationMmSRaw;
FaultRawValue := FaultRaw;
END_METHOD

(* A run command goes to the drive; whether the drive runs, only its status word says. *)
METHOD PUBLIC Run
RunCommandValue := TRUE;
END_METHOD

METHOD PUBLIC Stop
RunCommandValue := FALSE;
END_METHOD

PUBLIC PROPERTY IsRunning : BOOL
GET
    IsRunning := RunningValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY IsAtSpeed : BOOL
GET
    (* The bowl is at speed while the drive runs and the speed sensor reads at least 6000 rpm. *)
    IsAtSpeed := RunningValue AND (BowlSpeedRpmValue >= REAL#6000.0);
END_GET
END_PROPERTY

PUBLIC PROPERTY HasFault : BOOL
GET
    (* A drive fault, or a vibration above 8 mm/s, the skid's illustrative limit. *)
    HasFault := DriveFaultValue OR (VibrationMmSValue > REAL#8.0);
END_GET
END_PROPERTY

PUBLIC PROPERTY BowlSpeedRpm : REAL
GET
    BowlSpeedRpm := BowlSpeedRpmValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY VibrationMmS : REAL
GET
    VibrationMmS := VibrationMmSValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY FaultCode : DWORD
GET
    IF DriveFaultValue THEN
        FaultCode := DWORD#16#50000000 OR WORD_TO_DWORD(FaultRawValue);
    ELSE
        FaultCode := DWORD#16#50000000 OR DWORD#16#F1;
    END_IF;
END_GET
END_PROPERTY

PUBLIC PROPERTY VendorTag : DWORD
GET
    VendorTag := DWORD#16#50000000;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunCommand : BOOL
GET
    RunCommand := RunCommandValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* A state of the separator: from the commands and the drive's answers it names the next state. A
   fault is a drive fault or a high vibration. *)
INTERFACE ISeparatorState
    PROPERTY StateId : INT
    GET
    END_GET
    END_PROPERTY

    METHOD OnExecute : INT
    VAR_INPUT
        StartCommand : BOOL;
        StartPressed : BOOL;
        DischargeRequest : BOOL;
        CipMode : BOOL;
        FaultReset : BOOL;
        AtSpeed : BOOL;
        FaultActive : BOOL;
    END_VAR
    END_METHOD
END_INTERFACE

(* Idle, the drive stopped: a press of start spins the bowl up. *)
FUNCTION_BLOCK IdleState IMPLEMENTS ISeparatorState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    StartPressed : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    FaultReset : BOOL;
    AtSpeed : BOOL;
    FaultActive : BOOL;
END_VAR
IF FaultActive THEN
    OnExecute := INT#90;
ELSIF StartPressed THEN
    OnExecute := INT#10;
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

(* Spin-up: at speed the separator produces, or cleans when cleaning is selected. *)
FUNCTION_BLOCK SpinUpState IMPLEMENTS ISeparatorState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    StartPressed : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    FaultReset : BOOL;
    AtSpeed : BOOL;
    FaultActive : BOOL;
END_VAR
IF FaultActive THEN
    OnExecute := INT#90;
ELSIF NOT StartCommand THEN
    OnExecute := INT#0;
ELSIF AtSpeed AND CipMode THEN
    OnExecute := INT#40;
ELSIF AtSpeed THEN
    OnExecute := INT#20;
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

(* Production, the feed valve open: a loss of speed is a fault; cleaning selected cleans, a
   discharge request discharges. *)
FUNCTION_BLOCK ProductionState IMPLEMENTS ISeparatorState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    StartPressed : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    FaultReset : BOOL;
    AtSpeed : BOOL;
    FaultActive : BOOL;
END_VAR
IF FaultActive THEN
    OnExecute := INT#90;
ELSIF NOT StartCommand THEN
    OnExecute := INT#0;
ELSIF NOT AtSpeed THEN
    OnExecute := INT#90;
ELSIF CipMode THEN
    OnExecute := INT#40;
ELSIF DischargeRequest THEN
    OnExecute := INT#30;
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

(* Discharge, the discharge valve open and the feed closed, while it is requested. *)
FUNCTION_BLOCK DischargeState IMPLEMENTS ISeparatorState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    StartPressed : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    FaultReset : BOOL;
    AtSpeed : BOOL;
    FaultActive : BOOL;
END_VAR
IF FaultActive THEN
    OnExecute := INT#90;
ELSIF NOT StartCommand THEN
    OnExecute := INT#0;
ELSIF NOT AtSpeed THEN
    OnExecute := INT#90;
ELSIF NOT DischargeRequest THEN
    OnExecute := INT#20;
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

(* Cleaning in place, the CIP valve open and the bowl at full speed, while it is selected. *)
FUNCTION_BLOCK CipState IMPLEMENTS ISeparatorState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    StartPressed : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    FaultReset : BOOL;
    AtSpeed : BOOL;
    FaultActive : BOOL;
END_VAR
IF FaultActive THEN
    OnExecute := INT#90;
ELSIF NOT StartCommand THEN
    OnExecute := INT#0;
ELSIF NOT AtSpeed THEN
    OnExecute := INT#90;
ELSIF NOT CipMode THEN
    OnExecute := INT#20;
ELSE
    OnExecute := INT#40;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#40;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Fault, the drive stopped: a reset once the cause has gone returns to idle, which waits for a new
   press of start. *)
FUNCTION_BLOCK FaultState IMPLEMENTS ISeparatorState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    StartPressed : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    FaultReset : BOOL;
    AtSpeed : BOOL;
    FaultActive : BOOL;
END_VAR
IF FaultReset AND NOT FaultActive THEN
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

(* The separator: it knows its drive only as ISeparatorDrive and its states only as ISeparatorState.
   It runs the drive in spin-up, production, discharge and cleaning, opens the valve of its state,
   and keeps the code of the fault that stopped it until the fault is reset. *)
FUNCTION_BLOCK SeparatorController
VAR
    AbbDrive : AbbSeparatorDriveAdapter;
    SiemensDrive : SiemensSeparatorDriveAdapter;
    Drive : ISeparatorDrive;
    Idle : IdleState;
    SpinUp : SpinUpState;
    Production : ProductionState;
    Discharge : DischargeState;
    Cip : CipState;
    Fault : FaultState;
    Current : ISeparatorState;
    StartEdge : R_TRIG;
    StateIdValue : INT;
    FeedValveOpenValue : BOOL;
    DischargeValveOpenValue : BOOL;
    CipValveOpenValue : BOOL;
    FaultCodeValue : DWORD;
END_VAR

METHOD PUBLIC Initialize
Drive := AbbDrive;
Current := Idle;
StateIdValue := INT#0;
END_METHOD

METHOD PUBLIC SelectDrive
VAR_INPUT
    UseSiemens : BOOL;
END_VAR
IF UseSiemens THEN
    Drive := SiemensDrive;
ELSE
    Drive := AbbDrive;
END_IF;
END_METHOD

METHOD PUBLIC ReadDriveStatus
VAR_INPUT
    UseSiemens : BOOL;
    StatusWord : WORD;
    SpeedFeedbackRpm : REAL;
    VibrationMmSRaw : REAL;
    FaultRaw : WORD;
END_VAR
SelectDrive(UseSiemens := UseSiemens);
Drive.Decode(StatusWord := StatusWord, SpeedFeedbackRpm := SpeedFeedbackRpm, VibrationMmSRaw := VibrationMmSRaw, FaultRaw := FaultRaw);
END_METHOD

METHOD PUBLIC ResolveState : ISeparatorState
VAR_INPUT
    StateId : INT;
END_VAR
IF StateId = INT#10 THEN
    ResolveState := SpinUp;
ELSIF StateId = INT#20 THEN
    ResolveState := Production;
ELSIF StateId = INT#30 THEN
    ResolveState := Discharge;
ELSIF StateId = INT#40 THEN
    ResolveState := Cip;
ELSIF StateId = INT#90 THEN
    ResolveState := Fault;
ELSE
    ResolveState := Idle;
END_IF;
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    StartCommand : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    FaultReset : BOOL;
    UseSiemens : BOOL;
END_VAR
VAR
    NextStateId : INT;
END_VAR
SelectDrive(UseSiemens := UseSiemens);
StartEdge(CLK := StartCommand);
NextStateId := Current.OnExecute(StartCommand := StartCommand, StartPressed := StartEdge.Q, DischargeRequest := DischargeRequest,
                                 CipMode := CipMode, FaultReset := FaultReset, AtSpeed := Drive.IsAtSpeed, FaultActive := Drive.HasFault);
IF NextStateId <> Current.StateId THEN
    IF NextStateId = INT#90 THEN
        IF Drive.HasFault THEN
            FaultCodeValue := Drive.FaultCode;
        ELSE
            (* No drive fault and no vibration: the bowl lost its speed. *)
            FaultCodeValue := Drive.VendorTag OR DWORD#16#F2;
        END_IF;
    ELSIF Current.StateId = INT#90 THEN
        FaultCodeValue := DWORD#0;
    END_IF;
    Current := ResolveState(StateId := NextStateId);
END_IF;
StateIdValue := Current.StateId;
FeedValveOpenValue := StateIdValue = INT#20;
DischargeValveOpenValue := StateIdValue = INT#30;
CipValveOpenValue := StateIdValue = INT#40;
IF (StateIdValue = INT#10) OR (StateIdValue = INT#20) OR (StateIdValue = INT#30) OR (StateIdValue = INT#40) THEN
    Drive.Run();
ELSE
    Drive.Stop();
END_IF;
Update := StateIdValue;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := StateIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY FeedValveOpen : BOOL
GET
    FeedValveOpen := FeedValveOpenValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY DischargeValveOpen : BOOL
GET
    DischargeValveOpen := DischargeValveOpenValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY CipValveOpen : BOOL
GET
    CipValveOpen := CipValveOpenValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY DriveRun : BOOL
GET
    DriveRun := Drive.RunCommand;
END_GET
END_PROPERTY

PUBLIC PROPERTY DriveRunning : BOOL
GET
    DriveRunning := Drive.IsRunning;
END_GET
END_PROPERTY

PUBLIC PROPERTY FaultCode : DWORD
GET
    FaultCode := FaultCodeValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The separator's program: it sets the separator up in its first scan, reads the drive's status word,
   speed, vibration and fault number in every scan, and writes the valves and the drive's run command. *)
PROGRAM Main
VAR
    Separator : SeparatorController;
    Configured : BOOL;
    StartCommand : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    UseSiemensDrive : BOOL;
    FaultReset : BOOL;
    StatusWordRaw : WORD;
    SpeedFeedbackRaw : INT;
    VibrationRaw : INT;
    FaultRaw : WORD;
    FeedValveOut : BOOL;
    DischargeValveOut : BOOL;
    CipValveOut : BOOL;
    DriveRunOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    StateId : INT;
    DriveRunning : BOOL;
    FeedValveOpen : BOOL;
    FaultCode : DWORD;
END_VAR

IF NOT Configured THEN
    Separator.Initialize();
    Configured := TRUE;
END_IF;
Separator.ReadDriveStatus(UseSiemens := UseSiemensDrive, StatusWord := StatusWordRaw, SpeedFeedbackRpm := INT_TO_REAL(SpeedFeedbackRaw),
                          VibrationMmSRaw := INT_TO_REAL(VibrationRaw) / REAL#10.0, FaultRaw := FaultRaw);
Separator.Update(StartCommand := StartCommand, DischargeRequest := DischargeRequest, CipMode := CipMode, FaultReset := FaultReset,
                 UseSiemens := UseSiemensDrive);
FeedValveOut := Separator.FeedValveOpen;
DischargeValveOut := Separator.DischargeValveOpen;
CipValveOut := Separator.CipValveOpen;
DriveRunOut := Separator.DriveRun;
StateId := Separator.StateId;
DriveRunning := Separator.DriveRunning;
FeedValveOpen := Separator.FeedValveOpen;
FaultCode := Separator.FaultCode;
END_PROGRAM
