(* The classic district pump station, one function block called once per 100 ms scan. The pump's
   speed follows the district's total demand, 2 % per m³/h up to 100 %: the local demand, and the
   north and east stations' demands, which arrive over a link. A remote demand is fresh while its
   quality is good and it is at most 30 s old; a stale one keeps its last fresh value, so that the
   district it serves is not cut off, and counts towards the stale alarm. Without suction pressure
   the pump stops: a class A alarm. *)
FUNCTION_BLOCK ClassicDistrictPumpNetwork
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
VAR_OUTPUT
    TotalDemandM3H : REAL;
    PumpSpeedPct : REAL;
    RemoteStaleCount : INT;
    ClassAAlarm : BOOL;
END_VAR
VAR
    NorthHeldM3H : REAL;
    EastHeldM3H : REAL;
END_VAR

RemoteStaleCount := INT#0;
IF NorthQualityGood AND NorthAgeSeconds <= INT#30 THEN
    NorthHeldM3H := NorthDemandM3H;
ELSE
    RemoteStaleCount := RemoteStaleCount + INT#1;
END_IF;
IF EastQualityGood AND EastAgeSeconds <= INT#30 THEN
    EastHeldM3H := EastDemandM3H;
ELSE
    RemoteStaleCount := RemoteStaleCount + INT#1;
END_IF;
TotalDemandM3H := LocalDemandM3H + NorthHeldM3H + EastHeldM3H;
ClassAAlarm := NOT SuctionHealthy;
IF ClassAAlarm THEN
    PumpSpeedPct := REAL#0.0;
ELSE
    PumpSpeedPct := LIMIT(REAL#0.0, TotalDemandM3H * REAL#2.0, REAL#100.0);
END_IF;
END_FUNCTION_BLOCK

(* The station's program: the demands come in m³/h, and the pump's speed goes out in percent. *)
PROGRAM Main
VAR
    Network : ClassicDistrictPumpNetwork;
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

Network(LocalDemandM3H := INT_TO_REAL(LocalDemandRaw), NorthDemandM3H := INT_TO_REAL(NorthDemandRaw),
        NorthQualityGood := NorthQualityGood, NorthAgeSeconds := NorthAgeSeconds, EastDemandM3H := INT_TO_REAL(EastDemandRaw),
        EastQualityGood := EastQualityGood, EastAgeSeconds := EastAgeSeconds, SuctionHealthy := SuctionHealthy);
PumpSpeedRaw := REAL_TO_INT(Network.PumpSpeedPct);
StaleAlarmOut := Network.RemoteStaleCount > INT#0;
END_PROGRAM
