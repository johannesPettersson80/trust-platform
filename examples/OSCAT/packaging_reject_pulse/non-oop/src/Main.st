(* The classic reject station: one function block. A defect detected at the reject position fires
   the reject solenoid once, for RejectTime, on the rising edge of DefectDetected: OSCAT's TP_X gives
   the pulse, and restarts it for a defect that comes while it runs; COUNT_DR counts the rejects.
   The task runs every 10 ms, so the pulse is right to 10 ms. *)
FUNCTION_BLOCK ClassicRejectStation
VAR_INPUT
    DefectDetected : BOOL;
    RejectTime : TIME := T#150ms;
END_VAR
VAR_OUTPUT
    RejectSolenoid : BOOL;
    RejectCount : DWORD;
END_VAR
VAR
    RejectPulse : TP_X;
    Rejects : COUNT_DR;
END_VAR

RejectPulse(IN := DefectDetected, PT := RejectTime);
RejectSolenoid := RejectPulse.Q;
Rejects(SetIn := FALSE, IN := DWORD#0, UP := DefectDetected, DN := FALSE, StepSize := DWORD#1, MX := DWORD#16#FFFFFFFF, RST := FALSE);
RejectCount := Rejects.CNT;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Station : ClassicRejectStation;
    DefectDetected : BOOL;
    RejectSolenoid : BOOL;
    RejectCount : DWORD;
END_VAR

Station(DefectDetected := DefectDetected);
RejectSolenoid := Station.RejectSolenoid;
RejectCount := Station.RejectCount;
END_PROGRAM
