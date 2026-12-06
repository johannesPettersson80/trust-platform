(* Adapter: what the motor cell needs from a drive, whatever its maker: its speed, whether it runs and
   whether it has tripped, and a run command with a speed. *)
INTERFACE IMotorDrive EXTENDS IComponent
    PROPERTY ActualSpeedHz : REAL
    GET
    END_GET
    END_PROPERTY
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
    METHOD Command
    VAR_INPUT
        SpeedReferenceHz : REAL;
        Direction : INT;
    END_VAR
    END_METHOD
    METHOD Stop
    END_METHOD
END_INTERFACE

(* What every adapter shares: the drive's status word and speed from the fieldbus, and the command it
   is given. Whether the drive runs or has tripped is read from the status word only, with the bits
   each maker's adapter names; a stop command does not pretend that the drive has stopped. *)
FUNCTION_BLOCK VendorDriveAdapter IMPLEMENTS IMotorDrive
VAR
    StatusWordValue : WORD;
    SpeedActualRaw : INT;
    RunRequestedValue : BOOL;
    SpeedReferenceValue : REAL;
    ReadyValue : BOOL;
END_VAR

METHOD PUBLIC RunningMask : WORD
RunningMask := WORD#0;
END_METHOD

METHOD PUBLIC FaultMask : WORD
FaultMask := WORD#0;
END_METHOD

METHOD PUBLIC VendorTag : DWORD
VendorTag := DWORD#0;
END_METHOD

METHOD PUBLIC ReadStatus
VAR_INPUT
    StatusWord : WORD;
    SpeedRaw : INT;
END_VAR
StatusWordValue := StatusWord;
SpeedActualRaw := SpeedRaw;
END_METHOD

METHOD PUBLIC Initialize
ReadyValue := TRUE;
END_METHOD

METHOD PUBLIC Reset
RunRequestedValue := FALSE;
SpeedReferenceValue := REAL#0.0;
END_METHOD

METHOD PUBLIC ClearError
END_METHOD

METHOD PUBLIC Snapshot : ComponentStatus
VAR
    Result : ComponentStatus;
END_VAR
Result.Ready := ReadyValue;
Result.Error := HasFault;
Snapshot := Result;
END_METHOD

METHOD PUBLIC Command
VAR_INPUT
    SpeedReferenceHz : REAL;
    Direction : INT;
END_VAR
RunRequestedValue := TRUE;
SpeedReferenceValue := SpeedReferenceHz;
END_METHOD

METHOD PUBLIC Stop
RunRequestedValue := FALSE;
SpeedReferenceValue := REAL#0.0;
END_METHOD

PUBLIC PROPERTY ActualSpeedHz : REAL
GET
    ActualSpeedHz := INT_TO_REAL(SpeedActualRaw) / REAL#10.0;
END_GET
END_PROPERTY

PUBLIC PROPERTY IsRunning : BOOL
GET
    IsRunning := (StatusWordValue AND RunningMask()) <> WORD#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY HasFault : BOOL
GET
    HasFault := (StatusWordValue AND FaultMask()) <> WORD#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY FaultCode : DWORD
GET
    FaultCode := DWORD#0;
    IF HasFault THEN
        FaultCode := VendorTag();
    END_IF;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunRequested : BOOL
GET
    RunRequested := RunRequestedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY SpeedReference : REAL
GET
    SpeedReference := SpeedReferenceValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Ready : BOOL
GET
    Ready := ReadyValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Error : BOOL
GET
    Error := HasFault;
END_GET
END_PROPERTY

PUBLIC PROPERTY ErrorId : WORD
GET
    ErrorId := WORD#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY Status : BYTE
GET
    Status := BYTE#0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* ABB ACS580, ABB Drives profile: bit 2 RDY_REF, operation enabled, and bit 3 TRIPPED. *)
FUNCTION_BLOCK AbbAcs580Adapter EXTENDS VendorDriveAdapter
METHOD PUBLIC OVERRIDE RunningMask : WORD
RunningMask := WORD#16#0004;
END_METHOD

METHOD PUBLIC OVERRIDE FaultMask : WORD
FaultMask := WORD#16#0008;
END_METHOD

METHOD PUBLIC OVERRIDE VendorTag : DWORD
VendorTag := DWORD#16#10000000;
END_METHOD
END_FUNCTION_BLOCK

(* Danfoss FC 302, FC profile: bit 11, in operation, and bit 3, trip. Bit 1 is drive ready and bit 8
   speed = reference, neither a fault nor running. *)
FUNCTION_BLOCK DanfossFc302Adapter EXTENDS VendorDriveAdapter
METHOD PUBLIC OVERRIDE RunningMask : WORD
RunningMask := WORD#16#0800;
END_METHOD

METHOD PUBLIC OVERRIDE FaultMask : WORD
FaultMask := WORD#16#0008;
END_METHOD

METHOD PUBLIC OVERRIDE VendorTag : DWORD
VendorTag := DWORD#16#20000000;
END_METHOD
END_FUNCTION_BLOCK

(* Siemens G120, PROFIdrive status word ZSW1: bit 2, operation enabled, and bit 3, fault present.
   Bit 10 is the speed comparison, not running. *)
FUNCTION_BLOCK SiemensG120Adapter EXTENDS VendorDriveAdapter
METHOD PUBLIC OVERRIDE RunningMask : WORD
RunningMask := WORD#16#0004;
END_METHOD

METHOD PUBLIC OVERRIDE FaultMask : WORD
FaultMask := WORD#16#0008;
END_METHOD

METHOD PUBLIC OVERRIDE VendorTag : DWORD
VendorTag := DWORD#16#30000000;
END_METHOD
END_FUNCTION_BLOCK

(* The motor cell: three conveyor drives of three makers, known only as IMotorDrive. A tripped drive
   counts as a fault whether the cell runs or not; the drives run while the run command is on, the
   pull cord is intact and no drive has tripped. *)
FUNCTION_BLOCK MotorCell
VAR
    Abb1 : AbbAcs580Adapter;
    Danfoss1 : DanfossFc302Adapter;
    Siemens1 : SiemensG120Adapter;
    Drive1 : IMotorDrive;
    Drive2 : IMotorDrive;
    Drive3 : IMotorDrive;
    RunningCountValue : INT;
    FaultCountValue : INT;
    LastFaultCodeValue : DWORD;
    RunAllowedValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
Abb1.Initialize();
Danfoss1.Initialize();
Siemens1.Initialize();
Drive1 := Abb1;
Drive2 := Danfoss1;
Drive3 := Siemens1;
END_METHOD

METHOD PUBLIC ReadStatus
VAR_INPUT
    AbbStatus : WORD;
    DanfossStatus : WORD;
    SiemensStatus : WORD;
END_VAR
Abb1.ReadStatus(StatusWord := AbbStatus, SpeedRaw := INT#0);
Danfoss1.ReadStatus(StatusWord := DanfossStatus, SpeedRaw := INT#0);
Siemens1.ReadStatus(StatusWord := SiemensStatus, SpeedRaw := INT#0);
END_METHOD

METHOD PRIVATE CountFault
VAR_INPUT
    Drive : IMotorDrive;
END_VAR
IF Drive.HasFault THEN
    FaultCountValue := FaultCountValue + INT#1;
    LastFaultCodeValue := Drive.FaultCode;
END_IF;
END_METHOD

METHOD PRIVATE ApplyDrive
VAR_INPUT
    Drive : IMotorDrive;
    SpeedHz : REAL;
END_VAR
IF RunAllowedValue THEN
    Drive.Command(SpeedReferenceHz := SpeedHz, Direction := INT#1);
ELSE
    Drive.Stop();
END_IF;
IF Drive.IsRunning THEN
    RunningCountValue := RunningCountValue + INT#1;
END_IF;
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    RunCommand : BOOL;
    PullCordOk : BOOL;
    SpeedHz : REAL;
END_VAR
FaultCountValue := INT#0;
LastFaultCodeValue := DWORD#0;
CountFault(Drive := Drive1);
CountFault(Drive := Drive2);
CountFault(Drive := Drive3);
RunAllowedValue := RunCommand AND PullCordOk AND FaultCountValue = INT#0;
RunningCountValue := INT#0;
ApplyDrive(Drive := Drive1, SpeedHz := SpeedHz);
ApplyDrive(Drive := Drive2, SpeedHz := SpeedHz);
ApplyDrive(Drive := Drive3, SpeedHz := SpeedHz);
Update := FaultCountValue;
END_METHOD

PUBLIC PROPERTY RunningCount : INT
GET
    RunningCount := RunningCountValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY FaultCount : INT
GET
    FaultCount := FaultCountValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY LastFaultCode : DWORD
GET
    LastFaultCode := LastFaultCodeValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunAllowed : BOOL
GET
    RunAllowed := RunAllowedValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The cell's program: it sets the cell up in its first scan, reads the three drives' status words
   from the fieldbus, and passes the run command, the pull cord and the speed setpoint, in tenths of
   a hertz, in every scan; the run command and the speed go out to the drives. *)
PROGRAM Main
VAR
    Cell : MotorCell;
    Configured : BOOL;
    RunCommand : BOOL;
    PullCordOk : BOOL;
    SpeedSetpointRaw : INT;
    AbbStatusWord : WORD;
    DanfossStatusWord : WORD;
    SiemensStatusWord : WORD;
    AnyFaultOut : BOOL;
    RunDrivesOut : BOOL;
    SpeedReferenceRaw : INT;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    RunningCount : INT;
    FaultCount : INT;
    LastFaultCode : DWORD;
END_VAR

IF NOT Configured THEN
    Cell.Initialize();
    Configured := TRUE;
END_IF;
Cell.ReadStatus(AbbStatus := AbbStatusWord, DanfossStatus := DanfossStatusWord, SiemensStatus := SiemensStatusWord);
Cell.Update(RunCommand := RunCommand, PullCordOk := PullCordOk, SpeedHz := INT_TO_REAL(SpeedSetpointRaw) / REAL#10.0);
AnyFaultOut := Cell.FaultCount > INT#0;
RunDrivesOut := Cell.RunAllowed;
IF Cell.RunAllowed THEN
    SpeedReferenceRaw := SpeedSetpointRaw;
ELSE
    SpeedReferenceRaw := INT#0;
END_IF;
RunningCount := Cell.RunningCount;
FaultCount := Cell.FaultCount;
LastFaultCode := Cell.LastFaultCode;
END_PROGRAM
