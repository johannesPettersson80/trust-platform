FUNCTION_BLOCK ClassicDosingScheduler
VAR
    PendingCommandType : INT;
    HasPending : BOOL;
    ExecutedCountValue : INT;
    RejectedCountValue : INT;
    LastCommandIdValue : DWORD;
    LastBeforePHValue : REAL;
END_VAR

METHOD PUBLIC Enqueue : BOOL
VAR_INPUT
    CommandType : INT;
END_VAR
IF HasPending THEN
    Enqueue := FALSE;
ELSE
    PendingCommandType := CommandType;
    HasPending := TRUE;
    Enqueue := TRUE;
END_IF;
END_METHOD

METHOD PUBLIC ExecuteNext : BOOL
VAR_INPUT
    CalibrationValid : BOOL;
    TankLevelMl : REAL;
    CurrentPH : REAL;
END_VAR
VAR
    RequiredVolume : REAL;
    CommandId : DWORD;
    SafePH : BOOL;
END_VAR
(* An empty queue is not a rejection. *)
IF NOT HasPending THEN
    ExecuteNext := FALSE;
    RETURN;
END_IF;
CASE PendingCommandType OF
    INT#1:
        RequiredVolume := REAL#120.0;
        CommandId := DWORD#16#C001;
    INT#2:
        RequiredVolume := REAL#250.0;
        CommandId := DWORD#16#C002;
ELSE
    RequiredVolume := REAL#80.0;
    CommandId := DWORD#16#C003;
END_CASE;
SafePH := (CurrentPH >= REAL#4.0) AND (CurrentPH <= REAL#9.0);
IF CalibrationValid AND SafePH AND (TankLevelMl >= RequiredVolume) THEN
    LastBeforePHValue := CurrentPH;
    LastCommandIdValue := CommandId;
    ExecutedCountValue := ExecutedCountValue + INT#1;
    ExecuteNext := TRUE;
ELSE
    RejectedCountValue := RejectedCountValue + INT#1;
    ExecuteNext := FALSE;
END_IF;
(* A rejection is final, as an execution: the command leaves the queue, and the operator issues it
   again. *)
HasPending := FALSE;
END_METHOD

PUBLIC PROPERTY ExecutedCount : INT
GET
    ExecutedCount := ExecutedCountValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RejectedCount : INT
GET
    RejectedCount := RejectedCountValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY LastCommandId : DWORD
GET
    LastCommandId := LastCommandIdValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Scheduler : ClassicDosingScheduler;
    PumpStart : BOOL;
    Dosed : BOOL;
END_VAR
(* The demonstration doses chlorine once, in the first scan; the pump start is a pulse of that scan. *)
PumpStart := FALSE;
IF NOT Dosed THEN
    Scheduler.Enqueue(CommandType := INT#1);
    PumpStart := Scheduler.ExecuteNext(CalibrationValid := TRUE, TankLevelMl := REAL#1000.0, CurrentPH := REAL#7.2);
    Dosed := TRUE;
END_IF;
END_PROGRAM
