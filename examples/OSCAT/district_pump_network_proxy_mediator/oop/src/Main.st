(* What the mediator needs from a station, local or remote: its demand and whether it is stale. *)
INTERFACE IStationProxy
    PROPERTY StationId : INT
    GET
    END_GET
    END_PROPERTY

    PROPERTY DemandM3H : REAL
    GET
    END_GET
    END_PROPERTY

    PROPERTY IsStale : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY QualityGood : BOOL
    GET
    END_GET
    END_PROPERTY

    METHOD UpdateProxy
    VAR_INPUT
        DemandM3H : REAL;
        QualityGoodInput : BOOL;
        AgeSeconds : INT;
    END_VAR
    END_METHOD
END_INTERFACE

(* The local station's own demand, read in this PLC's scan: never stale. *)
FUNCTION_BLOCK LocalStationProxy IMPLEMENTS IStationProxy
VAR
    DemandValue : REAL;
END_VAR

METHOD PUBLIC UpdateProxy
VAR_INPUT
    DemandM3H : REAL;
    QualityGoodInput : BOOL;
    AgeSeconds : INT;
END_VAR
DemandValue := DemandM3H;
END_METHOD

PUBLIC PROPERTY StationId : INT
GET
    StationId := INT#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY DemandM3H : REAL
GET
    DemandM3H := DemandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY IsStale : BOOL
GET
    IsStale := FALSE;
END_GET
END_PROPERTY

PUBLIC PROPERTY QualityGood : BOOL
GET
    QualityGood := TRUE;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Proxy: stands in for a remote station whose demand arrives over a link. The demand is fresh
   while its quality is good and it is at most 30 s old; while it is stale, the proxy answers with
   the last fresh demand and reports itself stale. *)
FUNCTION_BLOCK RemoteStationProxy IMPLEMENTS IStationProxy
VAR
    StationIdValue : INT;
    DemandValue : REAL;
    StaleValue : BOOL;
    QualityGoodValue : BOOL;
    LastAgeSecondsValue : INT;
END_VAR

METHOD PUBLIC Configure
VAR_INPUT
    StationId : INT;
END_VAR
StationIdValue := StationId;
END_METHOD

METHOD PUBLIC UpdateProxy
VAR_INPUT
    DemandM3H : REAL;
    QualityGoodInput : BOOL;
    AgeSeconds : INT;
END_VAR
QualityGoodValue := QualityGoodInput;
LastAgeSecondsValue := AgeSeconds;
StaleValue := (NOT QualityGoodInput) OR (AgeSeconds > INT#30);
IF NOT StaleValue THEN
    DemandValue := DemandM3H;
END_IF;
END_METHOD

PUBLIC PROPERTY StationId : INT
GET
    StationId := StationIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY DemandM3H : REAL
GET
    DemandM3H := DemandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY IsStale : BOOL
GET
    IsStale := StaleValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY QualityGood : BOOL
GET
    QualityGood := QualityGoodValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY LastAgeSeconds : INT
GET
    LastAgeSeconds := LastAgeSecondsValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Mediator: the stations do not know one another; the mediator adds their demands, held or fresh,
   counts the stale remotes for the alarm, and sets the pump's speed, 2 % per m³/h up to 100 %. Without
   suction pressure the pump stops: a class A alarm. *)
FUNCTION_BLOCK DemandMediator
VAR
    Local : LocalStationProxy;
    NorthRemote : RemoteStationProxy;
    EastRemote : RemoteStationProxy;
    TotalDemandM3HValue : REAL;
    PumpSpeedPctValue : REAL;
    RemoteStaleCountValue : INT;
    ClassAAlarmValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
NorthRemote.Configure(StationId := INT#1);
EastRemote.Configure(StationId := INT#2);
END_METHOD

METHOD PRIVATE AcceptProxy
VAR_INPUT
    Station : IStationProxy;
END_VAR
TotalDemandM3HValue := TotalDemandM3HValue + Station.DemandM3H;
IF Station.IsStale THEN
    RemoteStaleCountValue := RemoteStaleCountValue + INT#1;
END_IF;
END_METHOD

METHOD PUBLIC Update : REAL
VAR_INPUT
    LocalDemandM3H : REAL;
    NorthDemandM3H : REAL;
    NorthQualityGood : BOOL;
    NorthAgeSeconds : INT;
    EastDemandM3H : REAL;
    EastQualityGood : BOOL;
    EastAgeSeconds : INT;
    SuctionHealthy : BOOL;
END_VAR
Local.UpdateProxy(DemandM3H := LocalDemandM3H, QualityGoodInput := TRUE, AgeSeconds := INT#0);
NorthRemote.UpdateProxy(DemandM3H := NorthDemandM3H, QualityGoodInput := NorthQualityGood, AgeSeconds := NorthAgeSeconds);
EastRemote.UpdateProxy(DemandM3H := EastDemandM3H, QualityGoodInput := EastQualityGood, AgeSeconds := EastAgeSeconds);

TotalDemandM3HValue := REAL#0.0;
RemoteStaleCountValue := INT#0;
AcceptProxy(Station := Local);
AcceptProxy(Station := NorthRemote);
AcceptProxy(Station := EastRemote);

ClassAAlarmValue := NOT SuctionHealthy;
IF ClassAAlarmValue THEN
    PumpSpeedPctValue := REAL#0.0;
ELSE
    PumpSpeedPctValue := LIMIT(REAL#0.0, TotalDemandM3HValue * REAL#2.0, REAL#100.0);
END_IF;
Update := PumpSpeedPctValue;
END_METHOD

PUBLIC PROPERTY TotalDemandM3H : REAL
GET
    TotalDemandM3H := TotalDemandM3HValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY PumpSpeedPct : REAL
GET
    PumpSpeedPct := PumpSpeedPctValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RemoteStaleCount : INT
GET
    RemoteStaleCount := RemoteStaleCountValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ClassAAlarm : BOOL
GET
    ClassAAlarm := ClassAAlarmValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The station's program: it sets the mediator up in its first scan and passes it the demands, in
   m³/h, their quality and age, and the suction switch in every scan. *)
PROGRAM Main
VAR
    Network : DemandMediator;
    Configured : BOOL;
    LocalDemandRaw : INT;
    NorthDemandRaw : INT;
    EastDemandRaw : INT;
    NorthAgeSeconds : INT;
    EastAgeSeconds : INT;
    NorthQualityGood : BOOL;
    EastQualityGood : BOOL;
    SuctionHealthy : BOOL;
    PumpSpeedRaw : INT;
    StaleAlarmOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    TotalDemandM3H : REAL;
    PumpSpeedPct : REAL;
    RemoteStaleCount : INT;
    ClassAAlarm : BOOL;
END_VAR
IF NOT Configured THEN
    Network.Initialize();
    Configured := TRUE;
END_IF;
Network.Update(LocalDemandM3H := INT_TO_REAL(LocalDemandRaw), NorthDemandM3H := INT_TO_REAL(NorthDemandRaw), NorthQualityGood := NorthQualityGood, NorthAgeSeconds := NorthAgeSeconds, EastDemandM3H := INT_TO_REAL(EastDemandRaw), EastQualityGood := EastQualityGood, EastAgeSeconds := EastAgeSeconds, SuctionHealthy := SuctionHealthy);
PumpSpeedRaw := REAL_TO_INT(Network.PumpSpeedPct);
StaleAlarmOut := Network.RemoteStaleCount > INT#0;
TotalDemandM3H := Network.TotalDemandM3H;
PumpSpeedPct := Network.PumpSpeedPct;
RemoteStaleCount := Network.RemoteStaleCount;
ClassAAlarm := Network.ClassAAlarm;
END_PROGRAM
