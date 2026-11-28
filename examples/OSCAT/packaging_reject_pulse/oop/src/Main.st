(* The reject station: a defect detected at the reject position fires the reject solenoid once, for
   the configured reject time, on its rising edge. OSCAT's TP_X gives the pulse and restarts it for
   a defect that comes while it runs; the OSCAT OOP library's DwordCounter counts the rejects. *)
FUNCTION_BLOCK RejectStation
VAR
    RejectPulse : TP_X;
    Rejects : DwordCounter;
    RejectTimeValue : TIME := T#150ms;
END_VAR

METHOD PUBLIC Initialize
Rejects.Initialize();
END_METHOD

METHOD PUBLIC Configure
VAR_INPUT
    RejectTime : TIME;
END_VAR
RejectTimeValue := RejectTime;
END_METHOD

METHOD PUBLIC Update : BOOL
VAR_INPUT
    DefectDetected : BOOL;
END_VAR
RejectPulse(IN := DefectDetected, PT := RejectTimeValue);
Rejects.Update(Up := DefectDetected, Down := FALSE);
Update := RejectPulse.Q;
END_METHOD

PUBLIC PROPERTY RejectSolenoid : BOOL
GET
    RejectSolenoid := RejectPulse.Q;
END_GET
END_PROPERTY

PUBLIC PROPERTY RejectCount : DWORD
GET
    RejectCount := Rejects.Count;
END_GET
END_PROPERTY

PUBLIC PROPERTY RejectTime : TIME
GET
    RejectTime := RejectTimeValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The line's program: it sets the station up in its first scan and passes it the defect signal in
   every scan. The task runs every 10 ms. *)
PROGRAM Main
VAR
    Station : RejectStation;
    Configured : BOOL;
    DefectDetected : BOOL;
    RejectSolenoid : BOOL;
    RejectCount : DWORD;
END_VAR

IF NOT Configured THEN
    Station.Initialize();
    Station.Configure(RejectTime := T#150ms);
    Configured := TRUE;
END_IF;
RejectSolenoid := Station.Update(DefectDetected := DefectDetected);
RejectCount := Station.RejectCount;
END_PROGRAM
