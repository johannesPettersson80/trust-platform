(* What the mediator needs from a pump: its number, its health, its run seconds, and Run or Stop,
   one of which it calls in every scan. *)
INTERFACE IPump EXTENDS IComponent
    PROPERTY PumpId : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY IsHealthy : BOOL
    GET
    END_GET
    END_PROPERTY
    PROPERTY IsRunning : BOOL
    GET
    END_GET
    END_PROPERTY
    PROPERTY RunSeconds : UDINT
    GET
    END_GET
    END_PROPERTY
    PROPERTY SpeedReference : REAL
    GET
    END_GET
    END_PROPERTY
    METHOD Run
    VAR_INPUT
        SpeedReference : REAL;
    END_VAR
    END_METHOD
    METHOD Stop
    END_METHOD
END_INTERFACE

(* What the alarm bus needs from a subscriber: a method to call on each new alarm. *)
INTERFACE IAlarmSubscriber
    METHOD OnAlarm
    VAR_INPUT
        ClassId : BYTE;
        Code : DWORD;
        SourceId : INT;
    END_VAR
    END_METHOD
END_INTERFACE

(* A pump on its variable-speed drive. It runs only while it is healthy, and the OSCAT OOP
   library's OntimeMeter counts its run seconds on top of those it had when it was configured. *)
FUNCTION_BLOCK PumpDrive IMPLEMENTS IPump
VAR
    IdValue : INT;
    FaultValue : BOOL;
    RunningValue : BOOL;
    InitialSeconds : UDINT;
    SpeedValue : REAL;
    ReadyValue : BOOL;
    ErrorValue : BOOL;
    ErrorIdValue : WORD;
    StatusValue : BYTE;
    RuntimeMeter : OntimeMeter;
END_VAR

METHOD PUBLIC Configure
VAR_INPUT
    PumpId : INT;
    RunSeconds : UDINT;
END_VAR
IdValue := PumpId;
InitialSeconds := RunSeconds;
END_METHOD

METHOD PUBLIC SetFault
VAR_INPUT
    Faulted : BOOL;
END_VAR
FaultValue := Faulted;
END_METHOD

METHOD PUBLIC Initialize
ReadyValue := TRUE;
RuntimeMeter.Initialize();
RuntimeMeter.Reset();
ClearError();
END_METHOD

METHOD PUBLIC Reset
RunningValue := FALSE;
SpeedValue := REAL#0.0;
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

METHOD PUBLIC Run
VAR_INPUT
    SpeedReference : REAL;
END_VAR
RunningValue := NOT FaultValue;
IF RunningValue THEN
    SpeedValue := LIMIT(REAL#0.0, SpeedReference, REAL#100.0);
ELSE
    SpeedValue := REAL#0.0;
END_IF;
RuntimeMeter.Update(Input := RunningValue);
END_METHOD

METHOD PUBLIC Stop
RunningValue := FALSE;
SpeedValue := REAL#0.0;
RuntimeMeter.Update(Input := FALSE);
END_METHOD

PUBLIC PROPERTY PumpId : INT
GET
    PumpId := IdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY IsHealthy : BOOL
GET
    IsHealthy := NOT FaultValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY IsRunning : BOOL
GET
    IsRunning := RunningValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunSeconds : UDINT
GET
    RunSeconds := InitialSeconds + RuntimeMeter.Seconds;
END_GET
END_PROPERTY

PUBLIC PROPERTY SpeedReference : REAL
GET
    SpeedReference := SpeedValue;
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

(* A subscriber that counts the alarms and keeps their codes in the OSCAT OOP library's DwordFifo32,
   as a historian would. *)
FUNCTION_BLOCK HistorianAlarmSubscriber IMPLEMENTS IAlarmSubscriber
VAR
    LastCodeValue : DWORD;
    CountValue : INT;
    Journal : DwordFifo32;
END_VAR

METHOD PUBLIC Initialize
Journal.Initialize();
Journal.Reset();
LastCodeValue := DWORD#0;
CountValue := INT#0;
END_METHOD

METHOD PUBLIC OnAlarm
VAR_INPUT
    ClassId : BYTE;
    Code : DWORD;
    SourceId : INT;
END_VAR
LastCodeValue := Code;
CountValue := CountValue + INT#1;
IF Journal.Push(Value := Code) THEN
END_IF;
END_METHOD

PUBLIC PROPERTY Count : INT
GET
    Count := CountValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY LastCode : DWORD
GET
    LastCode := LastCodeValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* A subscriber that keeps the last alarm's code for the MQTT driver, which publishes the outputs. *)
FUNCTION_BLOCK MqttAlarmSubscriber IMPLEMENTS IAlarmSubscriber
VAR
    LastCodeValue : DWORD;
END_VAR

METHOD PUBLIC OnAlarm
VAR_INPUT
    ClassId : BYTE;
    Code : DWORD;
    SourceId : INT;
END_VAR
LastCodeValue := Code;
END_METHOD

PUBLIC PROPERTY LastCode : DWORD
GET
    LastCode := LastCodeValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Observer: the bus calls every subscriber on each new alarm, and knows them only as
   IAlarmSubscriber; it takes up to four. *)
FUNCTION_BLOCK AlarmBus
VAR
    Subscribers : ARRAY[1..4] OF IAlarmSubscriber;
    SubscriberCount : INT;
END_VAR

METHOD PUBLIC Subscribe
VAR_INPUT
    Subscriber : IAlarmSubscriber;
END_VAR
IF SubscriberCount < INT#4 THEN
    SubscriberCount := SubscriberCount + INT#1;
    Subscribers[SubscriberCount] := Subscriber;
END_IF;
END_METHOD

METHOD PUBLIC Publish
VAR_INPUT
    ClassId : BYTE;
    Code : DWORD;
    SourceId : INT;
END_VAR
VAR
    Index : INT;
END_VAR
FOR Index := INT#1 TO SubscriberCount DO
    Subscribers[Index].OnAlarm(ClassId := ClassId, Code := Code, SourceId := SourceId);
END_FOR;
END_METHOD
END_FUNCTION_BLOCK

(* Mediator: the pumps do not know one another; the mediator decides which run. A start, or a lead
   that is no longer healthy, makes the healthy pump with the fewest run seconds the lead. When the
   lead runs at 95 % or more for 10 s, the lag, the healthy pump with the fewest run seconds after
   the lead, starts; when the speed is at 40 % or less for 10 s, it stops. In every scan each pump
   gets Run or Stop, once, so that its meter counts. *)
FUNCTION_BLOCK LeadLagMediator
VAR
    Pumps : ARRAY[1..3] OF IPump;
    LeadValue : INT;
    LagValue : INT;
    WasEnabled : BOOL;
    StartLag : TON;
    StopLag : TON;
END_VAR

METHOD PUBLIC Bind
VAR_INPUT
    Pump1 : IPump;
    Pump2 : IPump;
    Pump3 : IPump;
END_VAR
Pumps[1] := Pump1;
Pumps[2] := Pump2;
Pumps[3] := Pump3;
END_METHOD

METHOD PRIVATE IsHealthyPump : BOOL
VAR_INPUT
    Id : INT;
END_VAR
IsHealthyPump := FALSE;
IF Id >= INT#1 AND Id <= INT#3 THEN
    IsHealthyPump := Pumps[Id].IsHealthy;
END_IF;
END_METHOD

METHOD PRIVATE FewestRunSeconds : INT
VAR_INPUT
    Exclude : INT;
END_VAR
VAR
    Index : INT;
END_VAR
FewestRunSeconds := INT#0;
FOR Index := INT#1 TO INT#3 DO
    IF Index <> Exclude AND Pumps[Index].IsHealthy THEN
        IF FewestRunSeconds = INT#0 THEN
            FewestRunSeconds := Index;
        ELSIF Pumps[Index].RunSeconds < Pumps[FewestRunSeconds].RunSeconds THEN
            FewestRunSeconds := Index;
        END_IF;
    END_IF;
END_FOR;
END_METHOD

METHOD PUBLIC Update
VAR_INPUT
    Enabled : BOOL;
    SpeedReference : REAL;
END_VAR
VAR
    Index : INT;
END_VAR
IF Enabled THEN
    IF NOT WasEnabled OR NOT IsHealthyPump(Id := LeadValue) THEN
        LeadValue := FewestRunSeconds(Exclude := INT#0);
        IF LagValue = LeadValue THEN
            LagValue := INT#0;
        END_IF;
    END_IF;
    IF NOT IsHealthyPump(Id := LagValue) THEN
        LagValue := INT#0;
    END_IF;
ELSE
    LeadValue := INT#0;
    LagValue := INT#0;
END_IF;
WasEnabled := Enabled;
StartLag(IN := LeadValue <> INT#0 AND LagValue = INT#0 AND SpeedReference >= REAL#95.0, PT := T#10s);
IF StartLag.Q THEN
    LagValue := FewestRunSeconds(Exclude := LeadValue);
END_IF;
StopLag(IN := LagValue <> INT#0 AND SpeedReference <= REAL#40.0, PT := T#10s);
IF StopLag.Q THEN
    LagValue := INT#0;
END_IF;
FOR Index := INT#1 TO INT#3 DO
    IF Index = LeadValue OR Index = LagValue THEN
        Pumps[Index].Run(SpeedReference := SpeedReference);
    ELSE
        Pumps[Index].Stop();
    END_IF;
END_FOR;
END_METHOD

PUBLIC PROPERTY LeadPumpId : INT
GET
    LeadPumpId := LeadValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY LagPumpId : INT
GET
    LagPumpId := LagValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The booster station: three pumps, the mediator, the alarm bus with its two subscribers, and the
   OSCAT OOP library's PidController for the header pressure (KP 5 % per bar, TN 2 s). A start
   without suction pressure (dry run) or without a healthy pump publishes an alarm once per
   occurrence. *)
FUNCTION_BLOCK BoosterStation
VAR
    Pump1 : PumpDrive;
    Pump2 : PumpDrive;
    Pump3 : PumpDrive;
    Mediator : LeadLagMediator;
    Alarms : AlarmBus;
    Historian : HistorianAlarmSubscriber;
    Mqtt : MqttAlarmSubscriber;
    Controller : PidController;
    DryRunEdge : R_TRIG;
    NoPumpEdge : R_TRIG;
    SpeedValue : REAL;
    AlarmActiveValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
VAR_INPUT
    Pump1Seconds : UDINT;
    Pump2Seconds : UDINT;
    Pump3Seconds : UDINT;
END_VAR
VAR
    Limits : RealRange;
    Gains : PidGains;
END_VAR
Pump1.Initialize();
Pump2.Initialize();
Pump3.Initialize();
Pump1.Configure(PumpId := INT#1, RunSeconds := Pump1Seconds);
Pump2.Configure(PumpId := INT#2, RunSeconds := Pump2Seconds);
Pump3.Configure(PumpId := INT#3, RunSeconds := Pump3Seconds);
Mediator.Bind(Pump1 := Pump1, Pump2 := Pump2, Pump3 := Pump3);
Historian.Initialize();
Alarms.Subscribe(Subscriber := Historian);
Alarms.Subscribe(Subscriber := Mqtt);
Limits.Low := REAL#0.0;
Limits.High := REAL#100.0;
Gains.Kp := REAL#5.0;
Gains.Tn := REAL#2.0;
Gains.Tv := REAL#0.0;
Controller.Initialize();
Controller.Configure(Gains := Gains, Limits := Limits, SupervisionBand := REAL#0.0, Offset := REAL#0.0);
END_METHOD

METHOD PUBLIC Update
VAR_INPUT
    StartCommand : BOOL;
    SuctionOk : BOOL;
    Pump1Fault : BOOL;
    Pump2Fault : BOOL;
    Pump3Fault : BOOL;
    HeaderPressure : REAL;
    PressureSetpoint : REAL;
END_VAR
VAR
    Enabled : BOOL;
    DryRun : BOOL;
    NoPump : BOOL;
END_VAR
Pump1.SetFault(Faulted := Pump1Fault);
Pump2.SetFault(Faulted := Pump2Fault);
Pump3.SetFault(Faulted := Pump3Fault);
Enabled := StartCommand AND SuctionOk;
IF Enabled THEN
    SpeedValue := Controller.Update(Actual := HeaderPressure, Target := PressureSetpoint);
ELSE
    (* Stopped: the controller is held in reset, so that the next start begins from zero; its
       output is not used. *)
    Controller.Reset();
    Controller.Update(Actual := HeaderPressure, Target := PressureSetpoint);
    SpeedValue := REAL#0.0;
END_IF;
Mediator.Update(Enabled := Enabled, SpeedReference := SpeedValue);
DryRun := StartCommand AND NOT SuctionOk;
NoPump := Enabled AND Mediator.LeadPumpId = INT#0;
DryRunEdge(CLK := DryRun);
NoPumpEdge(CLK := NoPump);
IF DryRunEdge.Q THEN
    Alarms.Publish(ClassId := BYTE#1, Code := DWORD#16#A201, SourceId := INT#0);
END_IF;
IF NoPumpEdge.Q THEN
    Alarms.Publish(ClassId := BYTE#1, Code := DWORD#16#A202, SourceId := INT#0);
END_IF;
AlarmActiveValue := DryRun OR NoPump;
END_METHOD

METHOD PUBLIC PumpRunSeconds : UDINT
VAR_INPUT
    PumpId : INT;
END_VAR
CASE PumpId OF
    1: PumpRunSeconds := Pump1.RunSeconds;
    2: PumpRunSeconds := Pump2.RunSeconds;
    3: PumpRunSeconds := Pump3.RunSeconds;
ELSE
    PumpRunSeconds := UDINT#0;
END_CASE;
END_METHOD

PUBLIC PROPERTY LeadPumpId : INT
GET
    LeadPumpId := Mediator.LeadPumpId;
END_GET
END_PROPERTY

PUBLIC PROPERTY LagPumpId : INT
GET
    LagPumpId := Mediator.LagPumpId;
END_GET
END_PROPERTY

PUBLIC PROPERTY Pump1Running : BOOL
GET
    Pump1Running := Pump1.IsRunning;
END_GET
END_PROPERTY

PUBLIC PROPERTY Pump2Running : BOOL
GET
    Pump2Running := Pump2.IsRunning;
END_GET
END_PROPERTY

PUBLIC PROPERTY Pump3Running : BOOL
GET
    Pump3Running := Pump3.IsRunning;
END_GET
END_PROPERTY

PUBLIC PROPERTY RunningPumpCount : INT
GET
    RunningPumpCount := BOOL_TO_INT(Pump1.IsRunning) + BOOL_TO_INT(Pump2.IsRunning) + BOOL_TO_INT(Pump3.IsRunning);
END_GET
END_PROPERTY

PUBLIC PROPERTY SpeedCommand : REAL
GET
    SpeedCommand := SpeedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY AlarmActive : BOOL
GET
    AlarmActive := AlarmActiveValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY HistorianAlarmCount : INT
GET
    HistorianAlarmCount := Historian.Count;
END_GET
END_PROPERTY

PUBLIC PROPERTY LastAlarmCode : DWORD
GET
    LastAlarmCode := Mqtt.LastCode;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The station's program: it sets the station up in its first scan, with run seconds of 120, 20 and
   60 hours, and passes it the inputs in every scan; the header pressure comes in hundredths of a
   bar, and the speed command goes out in tenths of a percent. *)
PROGRAM Main
VAR
    Station : BoosterStation;
    Configured : BOOL;
    StartCommand : BOOL;
    SuctionOk : BOOL;
    Pump1Fault : BOOL;
    Pump2Fault : BOOL;
    Pump3Fault : BOOL;
    HeaderPressureRaw : INT;
    Pump1Enable : BOOL;
    Pump2Enable : BOOL;
    Pump3Enable : BOOL;
    SpeedCommandRaw : INT;
    AlarmOut : BOOL;
    AlarmCodeOut : WORD;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    LeadPumpId : INT;
    RunningPumpCount : INT;
    AlarmActive : BOOL;
END_VAR

IF NOT Configured THEN
    Station.Initialize(Pump1Seconds := UDINT#432000, Pump2Seconds := UDINT#72000, Pump3Seconds := UDINT#216000);
    Configured := TRUE;
END_IF;
Station.Update(StartCommand := StartCommand, SuctionOk := SuctionOk, Pump1Fault := Pump1Fault, Pump2Fault := Pump2Fault,
               Pump3Fault := Pump3Fault, HeaderPressure := INT_TO_REAL(HeaderPressureRaw) / REAL#100.0,
               PressureSetpoint := REAL#4.5);
Pump1Enable := Station.Pump1Running;
Pump2Enable := Station.Pump2Running;
Pump3Enable := Station.Pump3Running;
SpeedCommandRaw := REAL_TO_INT(Station.SpeedCommand * REAL#10.0);
AlarmOut := Station.AlarmActive;
AlarmCodeOut := DWORD_TO_WORD(Station.LastAlarmCode);
LeadPumpId := Station.LeadPumpId;
RunningPumpCount := Station.RunningPumpCount;
AlarmActive := Station.AlarmActive;
END_PROGRAM
