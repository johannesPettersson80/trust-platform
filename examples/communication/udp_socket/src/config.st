CONFIGURATION Config
RESOURCE TankRes ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Tank WITH MainTask : TankMonitor;
    PROGRAM Transmitter WITH MainTask : LevelTransmitter;
END_RESOURCE
VAR_CONFIG
    Transmitter.Off AT %IX0.0 : BOOL;
    Transmitter.Millimetres AT %IW2 : INT;
END_VAR
END_CONFIGURATION
