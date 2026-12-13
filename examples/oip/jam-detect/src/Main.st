PROGRAM Conveyor
VAR_EXTERNAL
    Start, Stop, Reset, Eye, BeltRun, Infeed, JamAlarm : BOOL;
END_VAR
VAR
    Dwell : TON;
END_VAR
Dwell(IN := BeltRun AND Eye, PT := T#2s);
JamAlarm := Dwell.Q OR (JamAlarm AND NOT Reset);
BeltRun := NOT (Stop OR JamAlarm) AND (Start OR BeltRun);
Infeed := BeltRun;
END_PROGRAM
CONFIGURATION Machine
    VAR_GLOBAL
        Start AT %IX0.0 : BOOL;
        Stop AT %IX0.1 : BOOL;
        Reset AT %IX0.2 : BOOL;
        Eye AT %IX0.3 : BOOL;
        BeltRun AT %QX0.0 : BOOL;
        Infeed AT %QX0.1 : BOOL;
        JamAlarm AT %QX0.2 : BOOL;
    END_VAR
    TASK Drive(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Line WITH Drive : Conveyor;
END_CONFIGURATION
