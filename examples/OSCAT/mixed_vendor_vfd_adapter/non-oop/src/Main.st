(* The classic motor cell, one function block called once per 100 ms scan: three conveyor drives of
   three makers run together. Each drive reports in its maker's status word whether it runs and
   whether it has tripped:
   - ABB Drives profile: bit 2 RDY_REF, operation enabled, and bit 3 TRIPPED;
   - Danfoss FC profile: bit 11, in operation, and bit 3, trip;
   - Siemens PROFIdrive ZSW1: bit 2, operation enabled, and bit 3, fault present.
   A tripped drive counts as a fault whether the cell runs or not, so that a drive that tripped at
   rest is seen before the next start. The drives run while the run command is on, the pull cord is
   intact and no drive has tripped. *)
FUNCTION_BLOCK ClassicMotorCell
VAR_INPUT
    RunCommand : BOOL;
    PullCordOk : BOOL;
    AbbStatus : WORD;
    DanfossStatus : WORD;
    SiemensStatus : WORD;
END_VAR
VAR_OUTPUT
    RunDrives : BOOL;
    AbbRunning : BOOL;
    DanfossRunning : BOOL;
    SiemensRunning : BOOL;
    RunningCount : INT;
    FaultCount : INT;
    LastFaultCode : DWORD;
END_VAR
VAR
    AbbFault : BOOL;
    DanfossFault : BOOL;
    SiemensFault : BOOL;
END_VAR

AbbRunning := (AbbStatus AND WORD#16#0004) <> WORD#0;
AbbFault := (AbbStatus AND WORD#16#0008) <> WORD#0;
DanfossRunning := (DanfossStatus AND WORD#16#0800) <> WORD#0;
DanfossFault := (DanfossStatus AND WORD#16#0008) <> WORD#0;
SiemensRunning := (SiemensStatus AND WORD#16#0004) <> WORD#0;
SiemensFault := (SiemensStatus AND WORD#16#0008) <> WORD#0;
RunningCount := BOOL_TO_INT(AbbRunning) + BOOL_TO_INT(DanfossRunning) + BOOL_TO_INT(SiemensRunning);
FaultCount := BOOL_TO_INT(AbbFault) + BOOL_TO_INT(DanfossFault) + BOOL_TO_INT(SiemensFault);
LastFaultCode := DWORD#0;
IF AbbFault THEN
    LastFaultCode := DWORD#16#10000000;
END_IF;
IF DanfossFault THEN
    LastFaultCode := DWORD#16#20000000;
END_IF;
IF SiemensFault THEN
    LastFaultCode := DWORD#16#30000000;
END_IF;
RunDrives := RunCommand AND PullCordOk AND FaultCount = INT#0;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Cell : ClassicMotorCell;
    RunCommand : BOOL;
    PullCordOk : BOOL;
    AbbStatus : WORD;
    DanfossStatus : WORD;
    SiemensStatus : WORD;
    RunDrives : BOOL;
END_VAR

Cell(RunCommand := RunCommand, PullCordOk := PullCordOk, AbbStatus := AbbStatus, DanfossStatus := DanfossStatus,
     SiemensStatus := SiemensStatus);
RunDrives := Cell.RunDrives;
END_PROGRAM
