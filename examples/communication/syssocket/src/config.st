CONFIGURATION Config
RESOURCE WeighingRes ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Station WITH MainTask : WeighingStation;
    PROGRAM Scale WITH MainTask : ScaleDevice;
END_RESOURCE
VAR_CONFIG
    Scale.Off AT %IX0.0 : BOOL;
    Scale.Grams AT %IW2 : INT;
END_VAR
END_CONFIGURATION
