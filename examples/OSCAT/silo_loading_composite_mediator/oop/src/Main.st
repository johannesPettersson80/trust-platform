(* Composite: a single silo and the farm of silos answer the same questions, so the mediator can walk
   the farm's children without knowing what they are. *)
INTERFACE ISiloNode
    PROPERTY SiloId : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY ChildCount : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY Requesting : BOOL
    GET
    END_GET
    END_PROPERTY
    PROPERTY HighLevel : BOOL
    GET
    END_GET
    END_PROPERTY
    PROPERTY LevelPct : REAL
    GET
    END_GET
    END_PROPERTY
    METHOD GetChild : ISiloNode
    VAR_INPUT
        Index : INT;
    END_VAR
    END_METHOD
END_INTERFACE

(* One silo: whether it asks for material, its level, and the OSCAT OOP library's HysteresisSwitch,
   which marks it full above 90 % and ready again below 85 %. *)
FUNCTION_BLOCK SiloNode IMPLEMENTS ISiloNode
VAR
    SiloIdValue : INT;
    RequestingValue : BOOL;
    LevelValue : REAL;
    HighLevelValue : BOOL;
    FullSwitch : HysteresisSwitch;
END_VAR

METHOD PUBLIC Configure
VAR_INPUT
    Id : INT;
END_VAR
VAR
    Limits : RealRange;
END_VAR
SiloIdValue := Id;
Limits.Low := REAL#85.0;
Limits.High := REAL#90.0;
FullSwitch.Initialize();
FullSwitch.SetLimits(Limits := Limits);
END_METHOD

METHOD PUBLIC UpdateSilo
VAR_INPUT
    Request : BOOL;
    LevelPct : REAL;
END_VAR
RequestingValue := Request;
LevelValue := LevelPct;
HighLevelValue := FullSwitch.Update(MeasuredValue := LevelPct);
END_METHOD

METHOD PUBLIC GetChild : ISiloNode
VAR_INPUT
    Index : INT;
END_VAR
GetChild := THIS;
END_METHOD

PUBLIC PROPERTY SiloId : INT
GET
    SiloId := SiloIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ChildCount : INT
GET
    ChildCount := INT#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY Requesting : BOOL
GET
    Requesting := RequestingValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY HighLevel : BOOL
GET
    HighLevel := HighLevelValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY LevelPct : REAL
GET
    LevelPct := LevelValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The farm of three silos, itself a node: it asks while any silo asks. *)
FUNCTION_BLOCK SiloFarm IMPLEMENTS ISiloNode
VAR
    Silo1 : SiloNode;
    Silo2 : SiloNode;
    Silo3 : SiloNode;
END_VAR

METHOD PUBLIC Initialize
Silo1.Configure(Id := INT#1);
Silo2.Configure(Id := INT#2);
Silo3.Configure(Id := INT#3);
END_METHOD

METHOD PUBLIC UpdateFarm
VAR_INPUT
    Request1 : BOOL;
    Level1 : REAL;
    Request2 : BOOL;
    Level2 : REAL;
    Request3 : BOOL;
    Level3 : REAL;
END_VAR
Silo1.UpdateSilo(Request := Request1, LevelPct := Level1);
Silo2.UpdateSilo(Request := Request2, LevelPct := Level2);
Silo3.UpdateSilo(Request := Request3, LevelPct := Level3);
END_METHOD

METHOD PUBLIC GetChild : ISiloNode
VAR_INPUT
    Index : INT;
END_VAR
IF Index = INT#1 THEN
    GetChild := Silo1;
ELSIF Index = INT#2 THEN
    GetChild := Silo2;
ELSE
    GetChild := Silo3;
END_IF;
END_METHOD

PUBLIC PROPERTY SiloId : INT
GET
    SiloId := INT#100;
END_GET
END_PROPERTY

PUBLIC PROPERTY ChildCount : INT
GET
    ChildCount := INT#3;
END_GET
END_PROPERTY

PUBLIC PROPERTY Requesting : BOOL
GET
    Requesting := Silo1.Requesting OR Silo2.Requesting OR Silo3.Requesting;
END_GET
END_PROPERTY

PUBLIC PROPERTY HighLevel : BOOL
GET
    HighLevel := Silo1.HighLevel AND Silo2.HighLevel AND Silo3.HighLevel;
END_GET
END_PROPERTY

PUBLIC PROPERTY LevelPct : REAL
GET
    LevelPct := (Silo1.LevelPct + Silo2.LevelPct + Silo3.LevelPct) / REAL#3.0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Mediator: the silos do not know one another; the mediator owns the conveying line. When nothing
   is conveying, the emptiest silo that asks and is not full gets the route. When that silo is full
   or no longer asks, the feeder stops and the blower purges the line for 10 s with the diverter
   still set; only then is the route free, so that no diverter moves with material in the line. *)
FUNCTION_BLOCK TransferPathMediator
VAR
    ActiveSilo : ISiloNode;
    ActiveSiloIdValue : INT;
    PurgingValue : BOOL;
    Purge : TON;
END_VAR

METHOD PUBLIC Grant : INT
VAR_INPUT
    Farm : ISiloNode;
END_VAR
VAR
    Candidate : ISiloNode;
    Index : INT;
    Found : BOOL;
    LowestLevel : REAL;
END_VAR
IF ActiveSiloIdValue <> INT#0 AND NOT PurgingValue THEN
    IF ActiveSilo.HighLevel OR NOT ActiveSilo.Requesting THEN
        PurgingValue := TRUE;
    END_IF;
END_IF;
Purge(IN := PurgingValue, PT := T#10s);
IF Purge.Q THEN
    PurgingValue := FALSE;
    ActiveSiloIdValue := INT#0;
END_IF;
IF ActiveSiloIdValue = INT#0 THEN
    FOR Index := INT#1 TO Farm.ChildCount DO
        Candidate := Farm.GetChild(Index := Index);
        IF Candidate.Requesting AND NOT Candidate.HighLevel THEN
            IF NOT Found OR Candidate.LevelPct < LowestLevel THEN
                ActiveSilo := Candidate;
                LowestLevel := Candidate.LevelPct;
                Found := TRUE;
            END_IF;
        END_IF;
    END_FOR;
    IF Found THEN
        ActiveSiloIdValue := ActiveSilo.SiloId;
    END_IF;
END_IF;
Grant := ActiveSiloIdValue;
END_METHOD

PUBLIC PROPERTY ActiveSiloId : INT
GET
    ActiveSiloId := ActiveSiloIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Purging : BOOL
GET
    Purging := PurgingValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY BlowerRunning : BOOL
GET
    BlowerRunning := ActiveSiloIdValue <> INT#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY FeederRunning : BOOL
GET
    FeederRunning := ActiveSiloIdValue <> INT#0 AND NOT PurgingValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The loading system: the farm and the mediator. *)
FUNCTION_BLOCK SiloLoadingSystem
VAR
    Farm : SiloFarm;
    Mediator : TransferPathMediator;
END_VAR

METHOD PUBLIC Initialize
Farm.Initialize();
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    Request1 : BOOL;
    Level1 : REAL;
    Request2 : BOOL;
    Level2 : REAL;
    Request3 : BOOL;
    Level3 : REAL;
END_VAR
Farm.UpdateFarm(Request1 := Request1, Level1 := Level1, Request2 := Request2, Level2 := Level2, Request3 := Request3, Level3 := Level3);
Update := Mediator.Grant(Farm := Farm);
END_METHOD

PUBLIC PROPERTY ActiveSiloId : INT
GET
    ActiveSiloId := Mediator.ActiveSiloId;
END_GET
END_PROPERTY

PUBLIC PROPERTY Purging : BOOL
GET
    Purging := Mediator.Purging;
END_GET
END_PROPERTY

PUBLIC PROPERTY BlowerRunning : BOOL
GET
    BlowerRunning := Mediator.BlowerRunning;
END_GET
END_PROPERTY

PUBLIC PROPERTY FeederRunning : BOOL
GET
    FeederRunning := Mediator.FeederRunning;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The loader's program: it sets the system up in its first scan and passes it the silos' requests
   and levels, in percent, in every scan; the feeder has its own output. *)
PROGRAM Main
VAR
    System : SiloLoadingSystem;
    Configured : BOOL;
    Silo1Request : BOOL;
    Silo2Request : BOOL;
    Silo3Request : BOOL;
    Silo1LevelRaw : INT;
    Silo2LevelRaw : INT;
    Silo3LevelRaw : INT;
    BlowerOut : BOOL;
    Diverter1Out : BOOL;
    Diverter2Out : BOOL;
    Diverter3Out : BOOL;
    FeederOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    ActiveSiloId : INT;
    BlowerRunning : BOOL;
    FeederRunning : BOOL;
END_VAR

IF NOT Configured THEN
    System.Initialize();
    Configured := TRUE;
END_IF;
System.Update(Request1 := Silo1Request, Level1 := INT_TO_REAL(Silo1LevelRaw), Request2 := Silo2Request,
              Level2 := INT_TO_REAL(Silo2LevelRaw), Request3 := Silo3Request, Level3 := INT_TO_REAL(Silo3LevelRaw));
BlowerOut := System.BlowerRunning;
FeederOut := System.FeederRunning;
Diverter1Out := System.ActiveSiloId = INT#1;
Diverter2Out := System.ActiveSiloId = INT#2;
Diverter3Out := System.ActiveSiloId = INT#3;
ActiveSiloId := System.ActiveSiloId;
BlowerRunning := System.BlowerRunning;
FeederRunning := System.FeederRunning;
END_PROGRAM
