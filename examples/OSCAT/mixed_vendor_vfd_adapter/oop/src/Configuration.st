CONFIGURATION MixedVendorVfdAdapterOopConfiguration
RESOURCE MixedVendorVfdAdapterOop ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Cell WITH MainTask : Main;
END_RESOURCE
VAR_CONFIG
    Cell.RunCommand AT %IX0.0 : BOOL;
    Cell.PullCordOk AT %IX0.1 : BOOL;
    Cell.SpeedSetpointRaw AT %IW2 : INT;
    Cell.AbbStatusWord AT %IW4 : WORD;
    Cell.DanfossStatusWord AT %IW6 : WORD;
    Cell.SiemensStatusWord AT %IW8 : WORD;
    Cell.AnyFaultOut AT %QX0.0 : BOOL;
    Cell.RunDrivesOut AT %QX0.1 : BOOL;
    Cell.SpeedReferenceRaw AT %QW2 : INT;
END_VAR
END_CONFIGURATION
