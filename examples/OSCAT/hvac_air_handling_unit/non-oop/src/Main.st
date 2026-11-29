(* The classic air handling unit, one function block called once per 100 ms scan. Its supply fan blows
   outdoor air through a heating coil, and OSCAT's CTRL_PI holds the supply temperature at its setpoint
   with the heating valve: the scheduled setpoint in comfort, 4 K lower in economy (ModeRequest 1).
   Below -5 °C outdoors the valve never closes below 20 %, so that freezing air never meets a closed
   coil. A tripped freeze stat stops the fan, closes the outdoor air damper and opens the heating valve
   fully, whatever else happens; smoke or a fan fault stops the fan and closes the damper. Each alarm
   holds until a reset once its cause has gone. *)
FUNCTION_BLOCK AhuClassic
VAR_INPUT
    ModeRequest : INT;
    OutdoorTemp : REAL;
    SupplyTemp : REAL;
    SupplySetpoint : REAL;
    SmokeClear : BOOL;
    FreezeStatClear : BOOL;
    SupplyFanHealthy : BOOL;
    AlarmReset : BOOL;
END_VAR
VAR_OUTPUT
    ActiveMode : INT;
    HeatingCommand : REAL;
    FanEnable : BOOL;
    OutdoorDamperOpen : BOOL;
    AlarmActive : BOOL;
    AlarmCode : DWORD;
END_VAR
VAR
    SmokeAlarm : BOOL;
    FrostAlarm : BOOL;
    FanAlarm : BOOL;
    Target : REAL;
    LowLimit : REAL;
    Heating : CTRL_PI;
END_VAR

IF AlarmReset THEN
    SmokeAlarm := NOT SmokeClear;
    FrostAlarm := NOT FreezeStatClear;
    FanAlarm := NOT SupplyFanHealthy;
ELSE
    SmokeAlarm := SmokeAlarm OR NOT SmokeClear;
    FrostAlarm := FrostAlarm OR NOT FreezeStatClear;
    FanAlarm := FanAlarm OR NOT SupplyFanHealthy;
END_IF;
IF FrostAlarm THEN
    ActiveMode := INT#3;
ELSIF ModeRequest = INT#1 THEN
    ActiveMode := INT#1;
    Target := SupplySetpoint - REAL#4.0;
ELSE
    ActiveMode := INT#2;
    Target := SupplySetpoint;
END_IF;
FanEnable := NOT (SmokeAlarm OR FrostAlarm OR FanAlarm);
OutdoorDamperOpen := FanEnable;
IF OutdoorTemp < REAL#-5.0 THEN
    LowLimit := REAL#20.0;
ELSE
    LowLimit := REAL#0.0;
END_IF;
Heating(ACT := SupplyTemp, SET_POINT := Target, KP := REAL#5.0, KI := REAL#0.5, LL := LowLimit, LH := REAL#100.0, RST := NOT FanEnable);
IF FrostAlarm THEN
    HeatingCommand := REAL#100.0;
ELSIF FanEnable THEN
    HeatingCommand := Heating.Y;
ELSE
    HeatingCommand := REAL#0.0;
END_IF;
AlarmActive := SmokeAlarm OR FrostAlarm OR FanAlarm;
IF SmokeAlarm THEN
    AlarmCode := DWORD#16#A100;
ELSIF FrostAlarm THEN
    AlarmCode := DWORD#16#A102;
ELSIF FanAlarm THEN
    AlarmCode := DWORD#16#A101;
ELSE
    AlarmCode := DWORD#0;
END_IF;
END_FUNCTION_BLOCK

(* The unit's program: the temperatures in tenths of a degree and the safety contacts from the inputs,
   the heating valve in percent, the fan, the damper and the fire alarm relay to the outputs. The
   scheduled supply setpoint is 21 °C. *)
PROGRAM Main
VAR
    Ahu : AhuClassic;
    ModeRequest : INT;
    OutdoorTempRaw : INT;
    SupplyTempRaw : INT;
    SmokeClear : BOOL;
    FreezeStatClear : BOOL;
    SupplyFanHealthy : BOOL;
    AlarmReset : BOOL;
    HeatingValveRaw : INT;
    SupplyFanEnable : BOOL;
    FireAlarmRelay : BOOL;
    OutdoorDamperOpen : BOOL;
END_VAR

Ahu(ModeRequest := ModeRequest, OutdoorTemp := INT_TO_REAL(OutdoorTempRaw) / REAL#10.0, SupplyTemp := INT_TO_REAL(SupplyTempRaw) / REAL#10.0,
    SupplySetpoint := REAL#21.0, SmokeClear := SmokeClear, FreezeStatClear := FreezeStatClear, SupplyFanHealthy := SupplyFanHealthy,
    AlarmReset := AlarmReset);
HeatingValveRaw := REAL_TO_INT(Ahu.HeatingCommand);
SupplyFanEnable := Ahu.FanEnable;
FireAlarmRelay := NOT SmokeClear;
OutdoorDamperOpen := Ahu.OutdoorDamperOpen;
END_PROGRAM
