TYPE ClassicBoilerRoomStatus :
STRUCT
    OverallReady : BOOL;
    LeadBoilerId : INT;
    LeadBoilerLoad : REAL;
    LagBoilerActive : BOOL;
    ActiveAlarmCount : INT;
    HighestAlarmClass : BYTE;
    MqttPublishReady : BOOL;
END_STRUCT
END_TYPE

FUNCTION_BLOCK ClassicBoilerRoom
VAR
    RunningCommand : BOOL;
    PermissivesTrippedValue : BOOL;
    AlarmCountValue : INT;
    HighestClassValue : BYTE;
    MqttPublishReadyValue : BOOL;
    Boiler1Runtime : REAL := REAL#4200.0;
    Boiler2Runtime : REAL := REAL#3900.0;
    StatusValue : ClassicBoilerRoomStatus;
END_VAR

METHOD PUBLIC Initialize
AlarmCountValue := INT#0;
HighestClassValue := BYTE#0;
MqttPublishReadyValue := FALSE;
RunningCommand := FALSE;
END_METHOD

METHOD PUBLIC Start
RunningCommand := TRUE;
END_METHOD

METHOD PUBLIC Stop
RunningCommand := FALSE;
END_METHOD

METHOD PUBLIC Update : ClassicBoilerRoomStatus
VAR_INPUT
    GasPressureOk : BOOL;
    LowWaterOk : BOOL;
    EStopHealthy : BOOL;
    HeatDemand : REAL;
END_VAR
VAR
    DemandLoad : REAL;
END_VAR
StatusValue.OverallReady := GasPressureOk AND LowWaterOk AND EStopHealthy;
DemandLoad := LIMIT(REAL#0.0, HeatDemand, REAL#100.0);
IF NOT StatusValue.OverallReady THEN
    (* A permissive trip stops the room and counts one alarm per trip; the room fires again only
       after a new Start. *)
    RunningCommand := FALSE;
    IF NOT PermissivesTrippedValue THEN
        AlarmCountValue := AlarmCountValue + INT#1;
        HighestClassValue := BYTE#3;
        MqttPublishReadyValue := TRUE;
    END_IF;
    StatusValue.LeadBoilerLoad := REAL#0.0;
    StatusValue.LagBoilerActive := FALSE;
ELSIF RunningCommand THEN
    IF Boiler1Runtime <= Boiler2Runtime THEN
        StatusValue.LeadBoilerId := INT#1;
    ELSE
        StatusValue.LeadBoilerId := INT#2;
    END_IF;
    StatusValue.LeadBoilerLoad := DemandLoad;
    StatusValue.LagBoilerActive := DemandLoad > REAL#60.0;
ELSE
    StatusValue.LeadBoilerLoad := REAL#0.0;
    StatusValue.LagBoilerActive := FALSE;
END_IF;
PermissivesTrippedValue := NOT StatusValue.OverallReady;
StatusValue.ActiveAlarmCount := AlarmCountValue;
StatusValue.HighestAlarmClass := HighestClassValue;
StatusValue.MqttPublishReady := MqttPublishReadyValue;
Update := StatusValue;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Room : ClassicBoilerRoom;
    Snapshot : ClassicBoilerRoomStatus;
    Initialized : BOOL;
END_VAR
IF NOT Initialized THEN
    Room.Initialize();
    Room.Start();
    Initialized := TRUE;
END_IF;
Snapshot := Room.Update(GasPressureOk := TRUE, LowWaterOk := TRUE, EStopHealthy := TRUE, HeatDemand := REAL#80.0);
END_PROGRAM
