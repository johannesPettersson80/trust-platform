(* The classic cooling tower cell: one function block. Its body picks the season's thresholds, then
   stages the fan, arms the basin heater and opens the bleed valve; OSCAT's ONTIME counts the
   seconds the fan has run and how often it has started. *)
FUNCTION_BLOCK ClassicCoolingTower
VAR_INPUT
    SeasonRequest : INT;
    WaterTempC : REAL;
    OutdoorTempC : REAL;
    ConductivityUs : REAL;
END_VAR
VAR_OUTPUT
    FanStage : INT;
    BasinHeater : BOOL;
    BleedValve : BOOL;
    SeasonId : INT;
    FanRunSeconds : UDINT;
    FanStarts : UDINT;
END_VAR
VAR
    FanThreshold : REAL;
    FreezeThreshold : REAL;
    FanRunMeter : ONTIME;
END_VAR

IF SeasonRequest = INT#2 THEN
    SeasonId := INT#2;
    FanThreshold := REAL#32.0;
    FreezeThreshold := REAL#4.0;
ELSE
    SeasonId := INT#1;
    FanThreshold := REAL#26.0;
    FreezeThreshold := REAL#-10.0;
END_IF;

IF WaterTempC > (FanThreshold + REAL#5.0) THEN
    FanStage := INT#2;
ELSIF WaterTempC > FanThreshold THEN
    FanStage := INT#1;
ELSE
    FanStage := INT#0;
END_IF;
BasinHeater := OutdoorTempC < FreezeThreshold;
BleedValve := ConductivityUs > REAL#1800.0;
FanRunMeter(IN := FanStage > INT#0, RST := FALSE, SECONDS := FanRunSeconds, CYCLES := FanStarts);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Tower : ClassicCoolingTower;
    FanStage : INT;
END_VAR

Tower(SeasonRequest := INT#1, WaterTempC := REAL#32.0, OutdoorTempC := REAL#20.0, ConductivityUs := REAL#1000.0);
FanStage := Tower.FanStage;
END_PROGRAM
