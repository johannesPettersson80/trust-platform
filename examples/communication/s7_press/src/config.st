CONFIGURATION Config
RESOURCE PressRes ON PLC
    TASK CpuTask (INTERVAL := T#20ms, PRIORITY := 1);
    TASK CellTask (INTERVAL := T#100ms, PRIORITY := 2);
    PROGRAM Cpu WITH CpuTask : PressCpu;
    PROGRAM Cell WITH CellTask : PressCell;
END_RESOURCE
VAR_CONFIG
    Cpu.Off AT %IX0.0 : BOOL;
    Cell.Go AT %IX0.1 : BOOL;
    Cell.ReadAll AT %IX0.2 : BOOL;
END_VAR
END_CONFIGURATION
