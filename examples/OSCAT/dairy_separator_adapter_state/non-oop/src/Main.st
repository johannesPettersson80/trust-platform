(* The classic dairy separator, one function block called once per 50 ms scan. Its states: idle (0),
   spin-up (10), production (20) with the feed valve open, discharge (30) with the discharge valve
   open, cleaning in place (40) with the CIP valve open, and fault (90). The drive runs the bowl in
   spin-up, production, discharge and cleaning: a separator is cleaned at full speed.
   The drive reports in its status word, the ABB Drives profile or, with UseSiemens, the PROFIdrive
   status word ZSW1. In both, bit 2 is running (RDY_REF, operation enabled) and bit 3 a fault
   (TRIPPED, fault present). The bowl is at speed while the drive runs and the speed sensor reads at
   least 6000 rpm.
   A press of start spins the bowl up; at speed it produces, or cleans when cleaning is selected. A
   discharge request in production discharges, cleaning selected in production cleans, and the start
   command off stops. A loss of speed, a drive fault or a vibration above 8 mm/s is a fault: the
   drive stops, the valves close, and the fault code keeps the cause until a reset once the cause
   has gone. A reset never restarts the bowl; that takes a new press of start. *)
FUNCTION_BLOCK ClassicDairySeparator
VAR_INPUT
    StartCommand : BOOL;
    DischargeRequest : BOOL;
    CipMode : BOOL;
    FaultReset : BOOL;
    UseSiemens : BOOL;
    StatusWord : WORD;
    SpeedFeedbackRpm : REAL;
    VibrationMmS : REAL;
    FaultRaw : WORD;
END_VAR
VAR_OUTPUT
    StateId : INT;
    DriveRun : BOOL;
    DriveRunning : BOOL;
    FeedValveOpen : BOOL;
    DischargeValveOpen : BOOL;
    CipValveOpen : BOOL;
    FaultCode : DWORD;
END_VAR
VAR
    StartPressed : R_TRIG;
    DriveFault : BOOL;
    VibrationHigh : BOOL;
    AtSpeed : BOOL;
    VendorTag : DWORD;
END_VAR

DriveRunning := (StatusWord AND WORD#16#0004) <> WORD#0;
DriveFault := (StatusWord AND WORD#16#0008) <> WORD#0;
VibrationHigh := VibrationMmS > REAL#8.0;
AtSpeed := DriveRunning AND (SpeedFeedbackRpm >= REAL#6000.0);
StartPressed(CLK := StartCommand);
IF UseSiemens THEN
    VendorTag := DWORD#16#50000000;
ELSE
    VendorTag := DWORD#16#D0000000;
END_IF;
IF (DriveFault OR VibrationHigh) AND (StateId <> INT#90) THEN
    StateId := INT#90;
    IF DriveFault THEN
        FaultCode := VendorTag OR WORD_TO_DWORD(FaultRaw);
    ELSE
        FaultCode := VendorTag OR DWORD#16#F1;
    END_IF;
ELSE
    CASE StateId OF
        0:
            IF StartPressed.Q THEN
                StateId := INT#10;
            END_IF;
        10:
            IF NOT StartCommand THEN
                StateId := INT#0;
            ELSIF AtSpeed AND CipMode THEN
                StateId := INT#40;
            ELSIF AtSpeed THEN
                StateId := INT#20;
            END_IF;
        20:
            IF NOT StartCommand THEN
                StateId := INT#0;
            ELSIF NOT AtSpeed THEN
                StateId := INT#90;
                FaultCode := VendorTag OR DWORD#16#F2;
            ELSIF CipMode THEN
                StateId := INT#40;
            ELSIF DischargeRequest THEN
                StateId := INT#30;
            END_IF;
        30:
            IF NOT StartCommand THEN
                StateId := INT#0;
            ELSIF NOT AtSpeed THEN
                StateId := INT#90;
                FaultCode := VendorTag OR DWORD#16#F2;
            ELSIF NOT DischargeRequest THEN
                StateId := INT#20;
            END_IF;
        40:
            IF NOT StartCommand THEN
                StateId := INT#0;
            ELSIF NOT AtSpeed THEN
                StateId := INT#90;
                FaultCode := VendorTag OR DWORD#16#F2;
            ELSIF NOT CipMode THEN
                StateId := INT#20;
            END_IF;
        90:
            IF FaultReset AND NOT DriveFault AND NOT VibrationHigh THEN
                StateId := INT#0;
                FaultCode := DWORD#0;
            END_IF;
    END_CASE;
END_IF;
DriveRun := (StateId = INT#10) OR (StateId = INT#20) OR (StateId = INT#30) OR (StateId = INT#40);
FeedValveOpen := StateId = INT#20;
DischargeValveOpen := StateId = INT#30;
CipValveOpen := StateId = INT#40;
END_FUNCTION_BLOCK

(* The separator's program: the commands and the drive's status from the inputs, the valves and the
   drive's run command to the outputs, all through the function block's states. *)
PROGRAM Main
VAR
    Separator : ClassicDairySeparator;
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

Separator(StartCommand := StartCommand, DischargeRequest := DischargeRequest, CipMode := CipMode, FaultReset := FaultReset,
          UseSiemens := UseSiemensDrive, StatusWord := StatusWordRaw, SpeedFeedbackRpm := INT_TO_REAL(SpeedFeedbackRaw),
          VibrationMmS := INT_TO_REAL(VibrationRaw) / REAL#10.0, FaultRaw := FaultRaw);
FeedValveOut := Separator.FeedValveOpen;
DischargeValveOut := Separator.DischargeValveOpen;
CipValveOut := Separator.CipValveOpen;
DriveRunOut := Separator.DriveRun;
END_PROGRAM
