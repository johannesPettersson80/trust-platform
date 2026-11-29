CONFIGURATION TankFarmOopConfiguration
RESOURCE TankFarmOop ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Farm WITH MainTask : Main;
END_RESOURCE
VAR_CONFIG
    Farm.AreaStopCommand AT %IX0.0 : BOOL;
    Farm.AcknowledgeCommand AT %IX0.1 : BOOL;
    Farm.ResetCommand AT %IX0.2 : BOOL;
    Farm.AreaIndex AT %IW2 : INT;
    Farm.Level1Raw AT %IW4 : INT;
    Farm.Level2Raw AT %IW6 : INT;
    Farm.Level3Raw AT %IW8 : INT;
    Farm.Level4Raw AT %IW10 : INT;
    Farm.AreaStoppedOut AT %QX0.0 : BOOL;
    Farm.AlarmLampOut AT %QX0.1 : BOOL;
    Farm.AlarmHornOut AT %QX0.2 : BOOL;
END_VAR
END_CONFIGURATION
