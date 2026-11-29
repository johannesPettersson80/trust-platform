(* What the mediator needs from an infeed lane: its number, whether it is ready to send a carton,
   and the grant, which it gives each lane once in every scan. *)
INTERFACE IInfeedConveyor
    PROPERTY LaneId : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY Ready : BOOL
    GET
    END_GET
    END_PROPERTY
    PROPERTY Releasing : BOOL
    GET
    END_GET
    END_PROPERTY
    METHOD Grant
    VAR_INPUT
        Granted : BOOL;
        OutfeedReady : BOOL;
    END_VAR
    END_METHOD
END_INTERFACE

(* An infeed lane: a carton waits at its merge point, or it is jammed. Granted, it releases its
   carton while the outfeed is ready and it is not jammed. The OSCAT OOP library's DwordCounter
   counts its grants, one per carton, and its jams count once each. *)
FUNCTION_BLOCK InfeedConveyor IMPLEMENTS IInfeedConveyor
VAR
    LaneIdValue : INT;
    WaitingValue : BOOL;
    JammedValue : BOOL;
    ReleasingValue : BOOL;
    CartonCounter : DwordCounter;
    JamEdge : R_TRIG;
    JamCountValue : INT;
END_VAR

METHOD PUBLIC Configure
VAR_INPUT
    LaneId : INT;
END_VAR
LaneIdValue := LaneId;
CartonCounter.Initialize();
CartonCounter.Configure(StepSize := DWORD#1, MaxValue := DWORD#16#FFFFFFFF);
END_METHOD

METHOD PUBLIC UpdateLane
VAR_INPUT
    Waiting : BOOL;
    Jam : BOOL;
END_VAR
WaitingValue := Waiting;
JammedValue := Jam;
JamEdge(CLK := Jam);
IF JamEdge.Q THEN
    JamCountValue := JamCountValue + INT#1;
END_IF;
END_METHOD

METHOD PUBLIC Grant
VAR_INPUT
    Granted : BOOL;
    OutfeedReady : BOOL;
END_VAR
ReleasingValue := Granted AND OutfeedReady AND NOT JammedValue;
CartonCounter.Update(Up := Granted, Down := FALSE);
END_METHOD

PUBLIC PROPERTY LaneId : INT
GET
    LaneId := LaneIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Ready : BOOL
GET
    Ready := WaitingValue AND NOT JammedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Releasing : BOOL
GET
    Releasing := ReleasingValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Cartons : DWORD
GET
    Cartons := CartonCounter.Count;
END_GET
END_PROPERTY

PUBLIC PROPERTY JamCount : INT
GET
    JamCount := JamCountValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Mediator: the lanes do not know one another; the merge decides which one sends. A grant lets one
   carton go and holds until the carton has passed the photo-eye after the merge, so that no carton
   is cut off. After a gap of 0.5 s the next lane in turn after the last one gets the grant, if it
   is ready and the outfeed is ready. *)
FUNCTION_BLOCK MergeMediator
VAR
    Lane1 : InfeedConveyor;
    Lane2 : InfeedConveyor;
    Lane3 : InfeedConveyor;
    Lanes : ARRAY[1..3] OF IInfeedConveyor;
    GrantedLaneValue : INT;
    LastLane : INT;
    Gap : TON;
    CartonPassed : F_TRIG;
END_VAR

METHOD PUBLIC Initialize
Lane1.Configure(LaneId := INT#1);
Lane2.Configure(LaneId := INT#2);
Lane3.Configure(LaneId := INT#3);
Lanes[1] := Lane1;
Lanes[2] := Lane2;
Lanes[3] := Lane3;
END_METHOD

METHOD PRIVATE TryGrant : BOOL
VAR_INPUT
    Lane : IInfeedConveyor;
END_VAR
TryGrant := FALSE;
IF GrantedLaneValue = INT#0 AND Lane.Ready THEN
    GrantedLaneValue := Lane.LaneId;
    TryGrant := TRUE;
END_IF;
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    Lane1Waiting : BOOL;
    Lane1Jam : BOOL;
    Lane2Waiting : BOOL;
    Lane2Jam : BOOL;
    Lane3Waiting : BOOL;
    Lane3Jam : BOOL;
    DownstreamReady : BOOL;
    ExitEye : BOOL;
END_VAR
VAR
    Offset : INT;
    Index : INT;
END_VAR
Lane1.UpdateLane(Waiting := Lane1Waiting, Jam := Lane1Jam);
Lane2.UpdateLane(Waiting := Lane2Waiting, Jam := Lane2Jam);
Lane3.UpdateLane(Waiting := Lane3Waiting, Jam := Lane3Jam);
CartonPassed(CLK := ExitEye);
IF GrantedLaneValue <> INT#0 AND CartonPassed.Q THEN
    GrantedLaneValue := INT#0;
END_IF;
Gap(IN := GrantedLaneValue = INT#0, PT := T#500ms);
IF GrantedLaneValue = INT#0 AND Gap.Q AND DownstreamReady THEN
    FOR Offset := INT#1 TO INT#3 DO
        TryGrant(Lane := Lanes[(LastLane + Offset - INT#1) MOD INT#3 + INT#1]);
    END_FOR;
    IF GrantedLaneValue <> INT#0 THEN
        LastLane := GrantedLaneValue;
    END_IF;
END_IF;
FOR Index := INT#1 TO INT#3 DO
    Lanes[Index].Grant(Granted := Index = GrantedLaneValue, OutfeedReady := DownstreamReady);
END_FOR;
Update := GrantedLaneValue;
END_METHOD

PUBLIC PROPERTY GrantedLane : INT
GET
    GrantedLane := GrantedLaneValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Lane1Releasing : BOOL
GET
    Lane1Releasing := Lane1.Releasing;
END_GET
END_PROPERTY

PUBLIC PROPERTY Lane2Releasing : BOOL
GET
    Lane2Releasing := Lane2.Releasing;
END_GET
END_PROPERTY

PUBLIC PROPERTY Lane3Releasing : BOOL
GET
    Lane3Releasing := Lane3.Releasing;
END_GET
END_PROPERTY

METHOD PUBLIC LaneCartons : DWORD
VAR_INPUT
    LaneId : INT;
END_VAR
CASE LaneId OF
    1: LaneCartons := Lane1.Cartons;
    2: LaneCartons := Lane2.Cartons;
    3: LaneCartons := Lane3.Cartons;
ELSE
    LaneCartons := DWORD#0;
END_CASE;
END_METHOD

PUBLIC PROPERTY JamCount : INT
GET
    JamCount := Lane1.JamCount + Lane2.JamCount + Lane3.JamCount;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The merge's program: it sets the merge up in its first scan and passes it the lanes' photo-eyes
   and jam switches, the outfeed's ready signal and the photo-eye after the merge in every scan. *)
PROGRAM Main
VAR
    Merge : MergeMediator;
    Configured : BOOL;
    Lane1Waiting : BOOL;
    Lane2Waiting : BOOL;
    Lane3Waiting : BOOL;
    DownstreamReady : BOOL;
    Lane1Jam : BOOL;
    Lane2Jam : BOOL;
    Lane3Jam : BOOL;
    ExitEye : BOOL;
    Lane1Release : BOOL;
    Lane2Release : BOOL;
    Lane3Release : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    GrantedLane : INT;
    JamCount : INT;
END_VAR

IF NOT Configured THEN
    Merge.Initialize();
    Configured := TRUE;
END_IF;
Merge.Update(Lane1Waiting := Lane1Waiting, Lane1Jam := Lane1Jam, Lane2Waiting := Lane2Waiting, Lane2Jam := Lane2Jam,
             Lane3Waiting := Lane3Waiting, Lane3Jam := Lane3Jam, DownstreamReady := DownstreamReady, ExitEye := ExitEye);
Lane1Release := Merge.Lane1Releasing;
Lane2Release := Merge.Lane2Releasing;
Lane3Release := Merge.Lane3Releasing;
GrantedLane := Merge.GrantedLane;
JamCount := Merge.JamCount;
END_PROGRAM
