(* Composite: a tank, an area of tanks and the farm of areas answer the same questions and take the
   same commands, so a command given to a node reaches every tank below it. *)
INTERFACE IPlantNode
    PROPERTY NodeId : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY ChildCount : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY StoppedCount : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY ActiveAlarmCount : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY UnackedAlarmCount : INT
    GET
    END_GET
    END_PROPERTY
    METHOD GetChild : IPlantNode
    VAR_INPUT
        Index : INT;
    END_VAR
    END_METHOD
    METHOD StopTransfers
    END_METHOD
    METHOD ResetStops
    END_METHOD
    METHOD Acknowledge
    END_METHOD
END_INTERFACE

(* A tank: its high alarm, the OSCAT OOP library's HysteresisSwitch, is on above 90 % and off below
   85 %. A new alarm is unacknowledged until it is acknowledged, and stays so even when the tank falls
   back; an acknowledgement never clears an alarm whose tank is still high. A stop holds the tank's
   transfers until a reset. *)
FUNCTION_BLOCK TankNode IMPLEMENTS IPlantNode
VAR
    NodeIdValue : INT;
    StoppedValue : BOOL;
    ActiveValue : BOOL;
    UnackedValue : BOOL;
    HighAlarm : HysteresisSwitch;
END_VAR

METHOD PUBLIC Configure
VAR_INPUT
    NodeId : INT;
END_VAR
VAR
    Limits : RealRange;
END_VAR
NodeIdValue := NodeId;
Limits.Low := REAL#85.0;
Limits.High := REAL#90.0;
HighAlarm.Initialize();
HighAlarm.SetLimits(Limits := Limits);
END_METHOD

METHOD PUBLIC UpdateLevel
VAR_INPUT
    LevelPct : REAL;
END_VAR
VAR
    High : BOOL;
END_VAR
High := HighAlarm.Update(MeasuredValue := LevelPct);
IF High AND NOT ActiveValue THEN
    UnackedValue := TRUE;
END_IF;
ActiveValue := High;
END_METHOD

METHOD PUBLIC GetChild : IPlantNode
VAR_INPUT
    Index : INT;
END_VAR
GetChild := THIS;
END_METHOD

METHOD PUBLIC StopTransfers
StoppedValue := TRUE;
END_METHOD

METHOD PUBLIC ResetStops
StoppedValue := FALSE;
END_METHOD

METHOD PUBLIC Acknowledge
UnackedValue := FALSE;
END_METHOD

PUBLIC PROPERTY NodeId : INT
GET
    NodeId := NodeIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ChildCount : INT
GET
    ChildCount := INT#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY StoppedCount : INT
GET
    StoppedCount := BOOL_TO_INT(StoppedValue);
END_GET
END_PROPERTY

PUBLIC PROPERTY ActiveAlarmCount : INT
GET
    ActiveAlarmCount := BOOL_TO_INT(ActiveValue);
END_GET
END_PROPERTY

PUBLIC PROPERTY UnackedAlarmCount : INT
GET
    UnackedAlarmCount := BOOL_TO_INT(UnackedValue);
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* An area of two tanks: it passes each command to both and adds up their counts. *)
FUNCTION_BLOCK AreaNode IMPLEMENTS IPlantNode
VAR
    NodeIdValue : INT;
    Tank1 : TankNode;
    Tank2 : TankNode;
END_VAR

METHOD PUBLIC Configure
VAR_INPUT
    NodeId : INT;
    FirstTankId : INT;
END_VAR
NodeIdValue := NodeId;
Tank1.Configure(NodeId := FirstTankId);
Tank2.Configure(NodeId := FirstTankId + INT#1);
END_METHOD

METHOD PUBLIC UpdateLevels
VAR_INPUT
    Level1 : REAL;
    Level2 : REAL;
END_VAR
Tank1.UpdateLevel(LevelPct := Level1);
Tank2.UpdateLevel(LevelPct := Level2);
END_METHOD

METHOD PUBLIC GetChild : IPlantNode
VAR_INPUT
    Index : INT;
END_VAR
IF Index = INT#1 THEN
    GetChild := Tank1;
ELSE
    GetChild := Tank2;
END_IF;
END_METHOD

METHOD PUBLIC StopTransfers
Tank1.StopTransfers();
Tank2.StopTransfers();
END_METHOD

METHOD PUBLIC ResetStops
Tank1.ResetStops();
Tank2.ResetStops();
END_METHOD

METHOD PUBLIC Acknowledge
Tank1.Acknowledge();
Tank2.Acknowledge();
END_METHOD

PUBLIC PROPERTY NodeId : INT
GET
    NodeId := NodeIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ChildCount : INT
GET
    ChildCount := INT#2;
END_GET
END_PROPERTY

PUBLIC PROPERTY StoppedCount : INT
GET
    StoppedCount := Tank1.StoppedCount + Tank2.StoppedCount;
END_GET
END_PROPERTY

PUBLIC PROPERTY ActiveAlarmCount : INT
GET
    ActiveAlarmCount := Tank1.ActiveAlarmCount + Tank2.ActiveAlarmCount;
END_GET
END_PROPERTY

PUBLIC PROPERTY UnackedAlarmCount : INT
GET
    UnackedAlarmCount := Tank1.UnackedAlarmCount + Tank2.UnackedAlarmCount;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The farm of two areas, tanks 1 and 2 in area 1 and tanks 3 and 4 in area 2. *)
FUNCTION_BLOCK FarmNode IMPLEMENTS IPlantNode
VAR
    Area1 : AreaNode;
    Area2 : AreaNode;
END_VAR

METHOD PUBLIC Initialize
Area1.Configure(NodeId := INT#10, FirstTankId := INT#1);
Area2.Configure(NodeId := INT#20, FirstTankId := INT#3);
END_METHOD

METHOD PUBLIC UpdateLevels
VAR_INPUT
    Level1 : REAL;
    Level2 : REAL;
    Level3 : REAL;
    Level4 : REAL;
END_VAR
Area1.UpdateLevels(Level1 := Level1, Level2 := Level2);
Area2.UpdateLevels(Level1 := Level3, Level2 := Level4);
END_METHOD

METHOD PUBLIC StopArea
VAR_INPUT
    AreaIndex : INT;
END_VAR
VAR
    Area : IPlantNode;
END_VAR
IF AreaIndex = INT#1 OR AreaIndex = INT#2 THEN
    Area := GetChild(Index := AreaIndex);
    Area.StopTransfers();
END_IF;
END_METHOD

METHOD PUBLIC GetChild : IPlantNode
VAR_INPUT
    Index : INT;
END_VAR
IF Index = INT#1 THEN
    GetChild := Area1;
ELSE
    GetChild := Area2;
END_IF;
END_METHOD

METHOD PUBLIC StopTransfers
Area1.StopTransfers();
Area2.StopTransfers();
END_METHOD

METHOD PUBLIC ResetStops
Area1.ResetStops();
Area2.ResetStops();
END_METHOD

METHOD PUBLIC Acknowledge
Area1.Acknowledge();
Area2.Acknowledge();
END_METHOD

PUBLIC PROPERTY NodeId : INT
GET
    NodeId := INT#100;
END_GET
END_PROPERTY

PUBLIC PROPERTY ChildCount : INT
GET
    ChildCount := INT#2;
END_GET
END_PROPERTY

PUBLIC PROPERTY StoppedCount : INT
GET
    StoppedCount := Area1.StoppedCount + Area2.StoppedCount;
END_GET
END_PROPERTY

PUBLIC PROPERTY ActiveAlarmCount : INT
GET
    ActiveAlarmCount := Area1.ActiveAlarmCount + Area2.ActiveAlarmCount;
END_GET
END_PROPERTY

PUBLIC PROPERTY UnackedAlarmCount : INT
GET
    UnackedAlarmCount := Area1.UnackedAlarmCount + Area2.UnackedAlarmCount;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The farm's program: it sets the farm up in its first scan, passes it the four levels, in percent,
   in every scan, stops the area the operator names, and acknowledges and resets on the operator's
   rising edges. Walking the tree, the iterator, it counts the tanks in alarm; the alarm lamp is on
   while any alarm is active, and the horn while any is unacknowledged. *)
PROGRAM Main
VAR
    Farm : FarmNode;
    Configured : BOOL;
    Area : IPlantNode;
    Tank : IPlantNode;
    AreaNumber : INT;
    TankNumber : INT;
    AreaStopCommand : BOOL;
    AreaIndex : INT;
    AcknowledgeCommand : BOOL;
    ResetCommand : BOOL;
    Level1Raw : INT;
    Level2Raw : INT;
    Level3Raw : INT;
    Level4Raw : INT;
    AcknowledgeEdge : R_TRIG;
    ResetEdge : R_TRIG;
    TanksInAlarm : INT;
    AreaStoppedOut : BOOL;
    AlarmLampOut : BOOL;
    AlarmHornOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    ChildCount : INT;
    StoppedCount : INT;
    ActiveAlarmCount : INT;
END_VAR

IF NOT Configured THEN
    Farm.Initialize();
    Configured := TRUE;
END_IF;
Farm.UpdateLevels(Level1 := INT_TO_REAL(Level1Raw), Level2 := INT_TO_REAL(Level2Raw), Level3 := INT_TO_REAL(Level3Raw),
                  Level4 := INT_TO_REAL(Level4Raw));
IF AreaStopCommand THEN
    Farm.StopArea(AreaIndex := AreaIndex);
END_IF;
AcknowledgeEdge(CLK := AcknowledgeCommand);
IF AcknowledgeEdge.Q THEN
    Farm.Acknowledge();
END_IF;
ResetEdge(CLK := ResetCommand);
IF ResetEdge.Q THEN
    Farm.ResetStops();
END_IF;
TanksInAlarm := INT#0;
FOR AreaNumber := INT#1 TO Farm.ChildCount DO
    Area := Farm.GetChild(Index := AreaNumber);
    FOR TankNumber := INT#1 TO Area.ChildCount DO
        Tank := Area.GetChild(Index := TankNumber);
        TanksInAlarm := TanksInAlarm + Tank.ActiveAlarmCount;
    END_FOR;
END_FOR;
AreaStoppedOut := Farm.StoppedCount > INT#0;
AlarmLampOut := TanksInAlarm > INT#0;
AlarmHornOut := Farm.UnackedAlarmCount > INT#0;
ChildCount := Farm.ChildCount;
StoppedCount := Farm.StoppedCount;
ActiveAlarmCount := Farm.ActiveAlarmCount;
END_PROGRAM
