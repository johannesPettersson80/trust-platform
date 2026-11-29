CONFIGURATION TunnelWasherChainOopConfiguration
RESOURCE TunnelWasherChainOop ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Washer WITH MainTask : Main;
END_RESOURCE
VAR_CONFIG
    Washer.SoilLevelRaw AT %IW2 : INT;
    Washer.ConductivityRaw AT %IW4 : INT;
    Washer.RinseConductivityRaw AT %IW6 : INT;
    Washer.OperatorAvailable AT %IX0.0 : BOOL;
    Washer.BatchDone AT %IX0.1 : BOOL;
    Washer.DosePumpOut AT %QX0.0 : BOOL;
    Washer.RejectOut AT %QX0.1 : BOOL;
    Washer.ReleaseOut AT %QX0.2 : BOOL;
    Washer.RinseOut AT %QX0.3 : BOOL;
    Washer.HoldOut AT %QX0.4 : BOOL;
END_VAR
END_CONFIGURATION
