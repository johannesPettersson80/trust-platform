CONFIGURATION WarehouseConveyorMergeMediatorOopConfiguration
RESOURCE WarehouseConveyorMergeMediatorOop ON PLC
    TASK MainTask (INTERVAL := T#50ms, PRIORITY := 1);
    PROGRAM Merge WITH MainTask : Main;
END_RESOURCE
VAR_CONFIG
    Merge.Lane1Waiting AT %IX0.0 : BOOL;
    Merge.Lane2Waiting AT %IX0.1 : BOOL;
    Merge.Lane3Waiting AT %IX0.2 : BOOL;
    Merge.DownstreamReady AT %IX0.3 : BOOL;
    Merge.Lane1Jam AT %IX0.4 : BOOL;
    Merge.Lane2Jam AT %IX0.5 : BOOL;
    Merge.Lane3Jam AT %IX0.6 : BOOL;
    Merge.ExitEye AT %IX0.7 : BOOL;
    Merge.Lane1Release AT %QX0.0 : BOOL;
    Merge.Lane2Release AT %QX0.1 : BOOL;
    Merge.Lane3Release AT %QX0.2 : BOOL;
END_VAR
END_CONFIGURATION
