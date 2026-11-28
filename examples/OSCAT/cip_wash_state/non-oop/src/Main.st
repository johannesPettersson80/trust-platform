FUNCTION_BLOCK ClassicCipController
VAR
    CurrentStateValue : INT;
    TransitionCountValue : INT;
    CycleCounter : DwordCounter;
    AbortedValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
CurrentStateValue := INT#0;
TransitionCountValue := INT#0;
AbortedValue := FALSE;
CycleCounter.Initialize();
CycleCounter.Configure(StepSize := DWORD#1, MaxValue := DWORD#16#FFFFFFFF);
END_METHOD

METHOD PRIVATE TransitionTo
VAR_INPUT
    NextId : INT;
END_VAR
IF NextId <> CurrentStateValue THEN
    CurrentStateValue := NextId;
    TransitionCountValue := TransitionCountValue + INT#1;
    IF CurrentStateValue = INT#90 THEN
        AbortedValue := TRUE;
    END_IF;
END_IF;
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    StartCommand : BOOL;
    StepComplete : BOOL;
    ConductivityUs : REAL;
    CausticTempC : REAL;
    FlowOk : BOOL;
    EStopHealthy : BOOL;
END_VAR
IF NOT EStopHealthy THEN
    TransitionTo(NextId := INT#90);
ELSE
    CASE CurrentStateValue OF
        INT#0:
            IF StartCommand THEN
                TransitionTo(NextId := INT#10);
            END_IF;
        INT#10:
            IF NOT FlowOk THEN
                TransitionTo(NextId := INT#90);
            ELSIF StepComplete THEN
                TransitionTo(NextId := INT#20);
            END_IF;
        INT#20:
            IF NOT FlowOk THEN
                TransitionTo(NextId := INT#90);
            ELSIF (CausticTempC >= REAL#70.0) AND StepComplete THEN
                TransitionTo(NextId := INT#30);
            END_IF;
        INT#30:
            IF NOT FlowOk THEN
                TransitionTo(NextId := INT#90);
            ELSIF StepComplete THEN
                TransitionTo(NextId := INT#40);
            END_IF;
        INT#40:
            IF NOT FlowOk THEN
                TransitionTo(NextId := INT#90);
            ELSIF StepComplete THEN
                TransitionTo(NextId := INT#50);
            END_IF;
        INT#50:
            IF NOT FlowOk THEN
                TransitionTo(NextId := INT#90);
            ELSIF ConductivityUs < REAL#50.0 THEN
                TransitionTo(NextId := INT#100);
            END_IF;
        INT#100:
            (* A finished wash waits, as Idle does, for the next start. *)
            IF StartCommand THEN
                TransitionTo(NextId := INT#10);
            END_IF;
    END_CASE;
END_IF;
(* The counter counts the rising edges of its input: each entry into Done is one wash. *)
CycleCounter.Update(Up := CurrentStateValue = INT#100, Down := FALSE);
Update := CurrentStateValue;
END_METHOD

METHOD PUBLIC Acknowledge
(* The operator acknowledges an abort: the controller returns to Idle and the alarm clears. With the
   emergency stop still unhealthy, the next update aborts again. *)
IF CurrentStateValue = INT#90 THEN
    TransitionTo(NextId := INT#0);
    AbortedValue := FALSE;
END_IF;
END_METHOD

PUBLIC PROPERTY CurrentStateId : INT
GET
    CurrentStateId := CurrentStateValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY CycleCount : DWORD
GET
    CycleCount := CycleCounter.Count;
END_GET
END_PROPERTY

PUBLIC PROPERTY Aborted : BOOL
GET
    Aborted := AbortedValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Cip : ClassicCipController;
    StateId : INT;
    Initialized : BOOL;
END_VAR
IF NOT Initialized THEN
    Cip.Initialize();
    Initialized := TRUE;
END_IF;
StateId := Cip.Update(StartCommand := TRUE, StepComplete := FALSE, ConductivityUs := REAL#200.0, CausticTempC := REAL#75.0, FlowOk := TRUE, EStopHealthy := TRUE);
END_PROGRAM
