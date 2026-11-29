CONFIGURATION RoboticPalletizerCommandStateOopConfiguration
RESOURCE RoboticPalletizerCommandStateOop ON PLC
    TASK MainTask (INTERVAL := T#20ms, PRIORITY := 1);
    PROGRAM Cell WITH MainTask : Main;
END_RESOURCE
VAR_CONFIG
    Cell.BoxPresent AT %IX0.0 : BOOL;
    Cell.PalletReady AT %IX0.1 : BOOL;
    Cell.RobotHealthy AT %IX0.2 : BOOL;
    Cell.PickVacuumOk AT %IX0.3 : BOOL;
    Cell.RobotDone AT %IX0.4 : BOOL;
    Cell.FaultReset AT %IX0.5 : BOOL;
    Cell.RobotMoveOut AT %QX0.0 : BOOL;
    Cell.RejectOut AT %QX0.1 : BOOL;
    Cell.PalletIndexOut AT %QX0.2 : BOOL;
    Cell.RobotJobOut AT %QW2 : INT;
END_VAR
END_CONFIGURATION
