CONFIGURATION OpcUaFixture
VAR_GLOBAL
    counter : DINT := 42;
    ready : BOOL := TRUE;
    name : STRING := 'pump';
END_VAR
TASK Fast (INTERVAL := T#10ms, PRIORITY := 0);
PROGRAM App WITH Fast : Main;
END_CONFIGURATION

PROGRAM Main
VAR
    level : INT := 12;
    {attribute 'hide'}
    secret : INT := 9;
END_VAR
METHOD Tally : INT
VAR_STAT
    calls : INT := 100;
END_VAR
    calls := calls + 1;
    Tally := calls;
END_METHOD
END_PROGRAM
