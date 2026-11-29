CONFIGURATION FilterBackwashTemplateOopConfiguration
RESOURCE FilterBackwashTemplateOop ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Backwash WITH MainTask : Main;
END_RESOURCE
VAR_CONFIG
    Backwash.StartBackwash AT %IX0.0 : BOOL;
    Backwash.FlowOk AT %IX0.1 : BOOL;
    Backwash.FilterType AT %IW2 : INT;
    Backwash.TurbidityRaw AT %IW4 : INT;
    Backwash.BackwashValveOut AT %QX0.0 : BOOL;
    Backwash.RinseValveOut AT %QX0.1 : BOOL;
END_VAR
END_CONFIGURATION
