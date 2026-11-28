FUNCTION_BLOCK ClassicBessCabinet
VAR
    EnabledValue : BOOL;
    AlarmCountValue : INT;
    MqttPublishReadyValue : BOOL;
    PowerCommandValue : REAL;
    FireIsolatedValue : BOOL;
    FireTrippedValue : BOOL;
END_VAR
METHOD PUBLIC Enable
EnabledValue := TRUE;
END_METHOD
METHOD PUBLIC Update : REAL
VAR_INPUT
    StateOfChargePct : REAL;
    GridPowerCommandKw : REAL;
    FireInputHealthy : BOOL;
END_VAR
IF NOT FireInputHealthy THEN
    EnabledValue := FALSE;
    FireIsolatedValue := TRUE;
    PowerCommandValue := REAL#0.0;
    (* One alarm per fire trip: an input that stays unhealthy raises no new one. *)
    IF NOT FireTrippedValue THEN
        AlarmCountValue := AlarmCountValue + INT#1;
        MqttPublishReadyValue := TRUE;
    END_IF;
    FireTrippedValue := TRUE;
ELSE
    FireTrippedValue := FALSE;
    IF EnabledValue THEN
        FireIsolatedValue := FALSE;
        PowerCommandValue := LIMIT(REAL#-250.0, GridPowerCommandKw, REAL#250.0);
    END_IF;
END_IF;
Update := PowerCommandValue;
END_METHOD
PUBLIC PROPERTY AlarmCount : INT
GET
    AlarmCount := AlarmCountValue;
END_GET
END_PROPERTY
PUBLIC PROPERTY FireIsolated : BOOL
GET
    FireIsolated := FireIsolatedValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Cabinet : ClassicBessCabinet;
    Power : REAL;
    Initialized : BOOL;
END_VAR
IF NOT Initialized THEN
    Cabinet.Enable();
    Initialized := TRUE;
END_IF;
Power := Cabinet.Update(StateOfChargePct := REAL#70.0, GridPowerCommandKw := REAL#120.0, FireInputHealthy := TRUE);
END_PROGRAM
