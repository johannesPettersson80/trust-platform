// A motor station: the motor M1 runs from a press of Start until Stop, and an overload of its motor
// protection stops it and latches a fault, which a press of Reset clears once the overload is gone.
PROGRAM Main
VAR
    StartBtn AT %IX0.0 : BOOL;     // the Start push button, TRUE while pressed
    StopBtn AT %IX0.1 : BOOL;      // the Stop push button, TRUE while pressed
    FaultReset AT %IX0.2 : BOOL;   // the Reset push button, TRUE while pressed
    Overload AT %IX0.3 : BOOL;     // the motor protection's overload contact, TRUE while tripped
    MotorRun AT %QX0.0 : BOOL;     // the motor's contactor
    FaultLatched AT %QX0.1 : BOOL; // the fault lamp
    RunHours : LREAL := 0.0;       // the hours the motor has run
    CycleSeconds : LREAL := 0.02;  // the interval of the task MainTask, T#20ms, in seconds
    StartPressed : R_TRIG;
    ResetPressed : R_TRIG;
END_VAR

StartPressed(CLK := StartBtn);
ResetPressed(CLK := FaultReset);

// The overload latches the fault. A press of Reset clears it only once the overload is gone.
IF Overload THEN
    FaultLatched := TRUE;
ELSIF ResetPressed.Q THEN
    FaultLatched := FALSE;
END_IF;

// Stop and the fault win over Start, and only a new press of Start starts the motor.
IF StopBtn OR FaultLatched THEN
    MotorRun := FALSE;
ELSIF StartPressed.Q THEN
    MotorRun := TRUE;
END_IF;

IF MotorRun THEN
    RunHours := RunHours + CycleSeconds / 3600.0;
END_IF;
END_PROGRAM

// The screens: after the task that calls Hmi.Display, the runtime copies the values they show,
// applies their commands and reads the alarms.
PROGRAM Screens
VAR
    Display : Hmi.Display;
END_VAR
    Display();
END_PROGRAM

CONFIGURATION Config
RESOURCE Cpu ON PLC
    TASK MainTask (INTERVAL := T#20ms, PRIORITY := 1);
    PROGRAM Main WITH MainTask : Main;
    TASK ScreenTask (INTERVAL := T#250ms, PRIORITY := 10);
    PROGRAM Screens WITH ScreenTask : Screens;
END_RESOURCE
END_CONFIGURATION
