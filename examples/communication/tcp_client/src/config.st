CONFIGURATION Config
RESOURCE WeighingRes ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Station WITH MainTask : WeighingStation;
    PROGRAM Simulator WITH MainTask : ScaleSimulator;
END_RESOURCE
VAR_CONFIG
    Simulator.Off AT %IX0.0 : BOOL;
    Simulator.Grams AT %IW2 : INT;
END_VAR
END_CONFIGURATION
