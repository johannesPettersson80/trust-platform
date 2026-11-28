CONFIGURATION CraneHoistAdapterStateOopConfiguration
RESOURCE CraneHoistAdapterStateOop ON PLC
    TASK MainTask (INTERVAL := T#50ms, PRIORITY := 1);
    PROGRAM Crane WITH MainTask : Main;
END_RESOURCE
VAR_CONFIG
    Crane.LiftCommand AT %IX0.0 : BOOL;
    Crane.TravelCommand AT %IX0.1 : BOOL;
    Crane.LowerCommand AT %IX0.2 : BOOL;
    Crane.UpperLimit AT %IX0.3 : BOOL;
    Crane.Overload AT %IX0.4 : BOOL;
    Crane.ResetCommand AT %IX0.5 : BOOL;
    Crane.HoistStatusWord AT %IW2 : WORD;
    Crane.HoistFaultWord AT %IW4 : WORD;
    Crane.TravelStatusWord AT %IW6 : WORD;
    Crane.TravelFaultWord AT %IW8 : WORD;
    Crane.HoistUpOut AT %QX0.0 : BOOL;
    Crane.TravelEnableOut AT %QX0.1 : BOOL;
    Crane.AlarmOut AT %QX0.2 : BOOL;
    Crane.HoistDownOut AT %QX0.3 : BOOL;
END_VAR
END_CONFIGURATION
