(* An operating mode of the air handling unit: the supply temperature it controls to, whether the fan
   runs, and the heating valve it sets from the supply temperature controller's output. *)
INTERFACE IAhuStrategy EXTENDS IComponent
    PROPERTY ModeId : INT
    GET
    END_GET
    END_PROPERTY

    PROPERTY RunsFan : BOOL
    GET
    END_GET
    END_PROPERTY

    METHOD SupplySetpoint : REAL
    VAR_INPUT
        ScheduledSetpoint : REAL;
    END_VAR
    END_METHOD

    METHOD HeatingValve : REAL
    VAR_INPUT
        ControllerOutput : REAL;
    END_VAR
    END_METHOD
END_INTERFACE

(* Economy: the fan runs, and the supply is held 4 K below the scheduled setpoint. *)
FUNCTION_BLOCK EcoStrategy IMPLEMENTS IAhuStrategy
VAR
    ReadyValue : BOOL;
    ErrorValue : BOOL;
    ErrorIdValue : WORD;
    StatusValue : BYTE;
END_VAR

METHOD PUBLIC Initialize
ReadyValue := TRUE;
ClearError();
END_METHOD

METHOD PUBLIC Reset
ClearError();
END_METHOD

METHOD PUBLIC ClearError
ErrorValue := FALSE;
ErrorIdValue := WORD#0;
StatusValue := BYTE#0;
END_METHOD

METHOD PUBLIC Snapshot : ComponentStatus
VAR
    Result : ComponentStatus;
END_VAR
Result.Ready := ReadyValue;
Result.Error := ErrorValue;
Result.ErrorId := ErrorIdValue;
Result.Status := StatusValue;
Snapshot := Result;
END_METHOD

METHOD PUBLIC SupplySetpoint : REAL
VAR_INPUT
    ScheduledSetpoint : REAL;
END_VAR
SupplySetpoint := ScheduledSetpoint - REAL#4.0;
END_METHOD

METHOD PUBLIC HeatingValve : REAL
VAR_INPUT
    ControllerOutput : REAL;
END_VAR
HeatingValve := ControllerOutput;
END_METHOD

PUBLIC PROPERTY ModeId : INT
GET
    ModeId := INT#1;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunsFan : BOOL
GET
    RunsFan := TRUE;
END_GET
END_PROPERTY

PUBLIC PROPERTY Ready : BOOL
GET
    Ready := ReadyValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Error : BOOL
GET
    Error := ErrorValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ErrorId : WORD
GET
    ErrorId := ErrorIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Status : BYTE
GET
    Status := StatusValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Comfort: the fan runs, and the supply is held at the scheduled setpoint. *)
FUNCTION_BLOCK ComfortStrategy IMPLEMENTS IAhuStrategy
VAR
    ReadyValue : BOOL;
    ErrorValue : BOOL;
    ErrorIdValue : WORD;
    StatusValue : BYTE;
END_VAR

METHOD PUBLIC Initialize
ReadyValue := TRUE;
ClearError();
END_METHOD

METHOD PUBLIC Reset
ClearError();
END_METHOD

METHOD PUBLIC ClearError
ErrorValue := FALSE;
ErrorIdValue := WORD#0;
StatusValue := BYTE#0;
END_METHOD

METHOD PUBLIC Snapshot : ComponentStatus
VAR
    Result : ComponentStatus;
END_VAR
Result.Ready := ReadyValue;
Result.Error := ErrorValue;
Result.ErrorId := ErrorIdValue;
Result.Status := StatusValue;
Snapshot := Result;
END_METHOD

METHOD PUBLIC SupplySetpoint : REAL
VAR_INPUT
    ScheduledSetpoint : REAL;
END_VAR
SupplySetpoint := ScheduledSetpoint;
END_METHOD

METHOD PUBLIC HeatingValve : REAL
VAR_INPUT
    ControllerOutput : REAL;
END_VAR
HeatingValve := ControllerOutput;
END_METHOD

PUBLIC PROPERTY ModeId : INT
GET
    ModeId := INT#2;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunsFan : BOOL
GET
    RunsFan := TRUE;
END_GET
END_PROPERTY

PUBLIC PROPERTY Ready : BOOL
GET
    Ready := ReadyValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Error : BOOL
GET
    Error := ErrorValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ErrorId : WORD
GET
    ErrorId := ErrorIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Status : BYTE
GET
    Status := StatusValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Frost protection, while the freeze stat's alarm holds: the fan stops, so that no more cold air
   crosses the coil, and the heating valve opens fully to warm it. *)
FUNCTION_BLOCK FrostProtectStrategy IMPLEMENTS IAhuStrategy
VAR
    ReadyValue : BOOL;
    ErrorValue : BOOL;
    ErrorIdValue : WORD;
    StatusValue : BYTE;
END_VAR

METHOD PUBLIC Initialize
ReadyValue := TRUE;
ClearError();
END_METHOD

METHOD PUBLIC Reset
ClearError();
END_METHOD

METHOD PUBLIC ClearError
ErrorValue := FALSE;
ErrorIdValue := WORD#0;
StatusValue := BYTE#0;
END_METHOD

METHOD PUBLIC Snapshot : ComponentStatus
VAR
    Result : ComponentStatus;
END_VAR
Result.Ready := ReadyValue;
Result.Error := ErrorValue;
Result.ErrorId := ErrorIdValue;
Result.Status := StatusValue;
Snapshot := Result;
END_METHOD

METHOD PUBLIC SupplySetpoint : REAL
VAR_INPUT
    ScheduledSetpoint : REAL;
END_VAR
SupplySetpoint := ScheduledSetpoint;
END_METHOD

METHOD PUBLIC HeatingValve : REAL
VAR_INPUT
    ControllerOutput : REAL;
END_VAR
HeatingValve := REAL#100.0;
END_METHOD

PUBLIC PROPERTY ModeId : INT
GET
    ModeId := INT#3;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunsFan : BOOL
GET
    RunsFan := FALSE;
END_GET
END_PROPERTY

PUBLIC PROPERTY Ready : BOOL
GET
    Ready := ReadyValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Error : BOOL
GET
    Error := ErrorValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ErrorId : WORD
GET
    ErrorId := ErrorIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Status : BYTE
GET
    Status := StatusValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The air handling unit: it picks the strategy of the requested mode, or frost protection while the
   freeze stat's alarm holds, and holds the supply temperature with the OSCAT OOP library's
   PiController, one controller for every mode, so that a change of mode moves only the setpoint.
   Below -5 °C outdoors the valve never closes below 20 %. Smoke or a fan fault stops the fan and
   closes the outdoor air damper; each alarm holds until a reset once its cause has gone. *)
FUNCTION_BLOCK AhuController
VAR
    Eco : EcoStrategy;
    Comfort : ComfortStrategy;
    Frost : FrostProtectStrategy;
    ActiveStrategy : IAhuStrategy;
    Heating : PiController;
    Gains : PiGains;
    SmokeAlarmValue : BOOL;
    FrostAlarmValue : BOOL;
    FanAlarmValue : BOOL;
    ActiveModeValue : INT;
    HeatingCommandValue : REAL;
    FanEnableValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
Eco.Initialize();
Comfort.Initialize();
Frost.Initialize();
Heating.Initialize();
Gains.Kp := REAL#5.0;
Gains.Ki := REAL#0.5;
ActiveStrategy := Comfort;
ActiveModeValue := INT#0;
HeatingCommandValue := REAL#0.0;
FanEnableValue := FALSE;
END_METHOD

METHOD PUBLIC Update : REAL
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
VAR
    Limits : RealRange;
    ControllerOutput : REAL;
END_VAR
IF AlarmReset THEN
    SmokeAlarmValue := NOT SmokeClear;
    FrostAlarmValue := NOT FreezeStatClear;
    FanAlarmValue := NOT SupplyFanHealthy;
ELSE
    SmokeAlarmValue := SmokeAlarmValue OR NOT SmokeClear;
    FrostAlarmValue := FrostAlarmValue OR NOT FreezeStatClear;
    FanAlarmValue := FanAlarmValue OR NOT SupplyFanHealthy;
END_IF;
IF FrostAlarmValue THEN
    ActiveStrategy := Frost;
ELSIF ModeRequest = INT#1 THEN
    ActiveStrategy := Eco;
ELSE
    ActiveStrategy := Comfort;
END_IF;
ActiveModeValue := ActiveStrategy.ModeId;
FanEnableValue := ActiveStrategy.RunsFan AND NOT SmokeAlarmValue AND NOT FanAlarmValue;
IF OutdoorTemp < REAL#-5.0 THEN
    Limits.Low := REAL#20.0;
ELSE
    Limits.Low := REAL#0.0;
END_IF;
Limits.High := REAL#100.0;
Heating.Configure(Gains := Gains, Limits := Limits, SupervisionBand := REAL#0.0, Offset := REAL#0.0);
IF NOT FanEnableValue THEN
    (* The controller takes a reset in its next Update: reset it in every scan the fan stands, so that
       the scan the fan starts again computes afresh. *)
    Heating.Reset();
END_IF;
ControllerOutput := Heating.Update(Actual := SupplyTemp, Target := ActiveStrategy.SupplySetpoint(ScheduledSetpoint := SupplySetpoint));
IF FanEnableValue OR FrostAlarmValue THEN
    HeatingCommandValue := ActiveStrategy.HeatingValve(ControllerOutput := ControllerOutput);
ELSE
    HeatingCommandValue := REAL#0.0;
END_IF;
Update := HeatingCommandValue;
END_METHOD

PUBLIC PROPERTY ActiveMode : INT
GET
    ActiveMode := ActiveModeValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY HeatingCommand : REAL
GET
    HeatingCommand := HeatingCommandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY FanEnable : BOOL
GET
    FanEnable := FanEnableValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY OutdoorDamperOpen : BOOL
GET
    OutdoorDamperOpen := FanEnableValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY AlarmActive : BOOL
GET
    AlarmActive := SmokeAlarmValue OR FrostAlarmValue OR FanAlarmValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY AlarmCode : DWORD
GET
    IF SmokeAlarmValue THEN
        AlarmCode := DWORD#16#A100;
    ELSIF FrostAlarmValue THEN
        AlarmCode := DWORD#16#A102;
    ELSIF FanAlarmValue THEN
        AlarmCode := DWORD#16#A101;
    ELSE
        AlarmCode := DWORD#0;
    END_IF;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The unit's program: it sets the unit up in its first scan; the temperatures in tenths of a degree and
   the safety contacts come from the inputs, the heating valve in percent, the fan, the damper and the
   fire alarm relay go to the outputs. The scheduled supply setpoint is 21 °C. *)
PROGRAM Main
VAR
    Ahu : AhuController;
    Initialized : BOOL;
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
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    ActiveMode : INT;
    HeatingCommand : REAL;
    AlarmActive : BOOL;
    AlarmCode : DWORD;
END_VAR

IF NOT Initialized THEN
    Ahu.Initialize();
    Initialized := TRUE;
END_IF;
HeatingValveRaw := REAL_TO_INT(Ahu.Update(ModeRequest := ModeRequest, OutdoorTemp := INT_TO_REAL(OutdoorTempRaw) / REAL#10.0,
                                          SupplyTemp := INT_TO_REAL(SupplyTempRaw) / REAL#10.0, SupplySetpoint := REAL#21.0,
                                          SmokeClear := SmokeClear, FreezeStatClear := FreezeStatClear,
                                          SupplyFanHealthy := SupplyFanHealthy, AlarmReset := AlarmReset));
SupplyFanEnable := Ahu.FanEnable;
FireAlarmRelay := NOT SmokeClear;
OutdoorDamperOpen := Ahu.OutdoorDamperOpen;
ActiveMode := Ahu.ActiveMode;
HeatingCommand := Ahu.HeatingCommand;
AlarmActive := Ahu.AlarmActive;
AlarmCode := Ahu.AlarmCode;
END_PROGRAM
