(* Strategy: what the oven needs from a product's profile, its number, its setpoint and its conveyor
   speed. *)
INTERFACE IOvenProfile
    PROPERTY ProfileId : INT
    GET
    END_GET
    END_PROPERTY
    PROPERTY Setpoint : REAL
    GET
    END_GET
    END_PROPERTY
    METHOD ConveyorSpeed : REAL
    END_METHOD
END_INTERFACE

(* What the event bus needs from a subscriber: a method to call on each new event. *)
INTERFACE IOvenEventSubscriber
    METHOD OnOvenEvent
    VAR_INPUT
        EventClass : BYTE;
        EventCode : WORD;
        ProfileId : INT;
    END_VAR
    END_METHOD
END_INTERFACE

(* Bread bakes at 185 °C with the conveyor at 35 %. *)
FUNCTION_BLOCK BreadProfile IMPLEMENTS IOvenProfile
METHOD PUBLIC ConveyorSpeed : REAL
ConveyorSpeed := REAL#35.0;
END_METHOD

PUBLIC PROPERTY ProfileId : INT
GET
    ProfileId := INT#1;
END_GET
END_PROPERTY

PUBLIC PROPERTY Setpoint : REAL
GET
    Setpoint := REAL#185.0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Pizza bakes at 235 °C with the conveyor at 55 %. *)
FUNCTION_BLOCK PizzaProfile IMPLEMENTS IOvenProfile
METHOD PUBLIC ConveyorSpeed : REAL
ConveyorSpeed := REAL#55.0;
END_METHOD

PUBLIC PROPERTY ProfileId : INT
GET
    ProfileId := INT#2;
END_GET
END_PROPERTY

PUBLIC PROPERTY Setpoint : REAL
GET
    Setpoint := REAL#235.0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* A subscriber that counts the events, as a historian would. *)
FUNCTION_BLOCK OvenHistorianSubscriber IMPLEMENTS IOvenEventSubscriber
VAR
    EventCountValue : INT;
END_VAR

METHOD PUBLIC OnOvenEvent
VAR_INPUT
    EventClass : BYTE;
    EventCode : WORD;
    ProfileId : INT;
END_VAR
EventCountValue := EventCountValue + INT#1;
END_METHOD

PUBLIC PROPERTY EventCount : INT
GET
    EventCount := EventCountValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* A subscriber that keeps the last event's code for the MQTT driver, which publishes the outputs. *)
FUNCTION_BLOCK OvenMqttSubscriber IMPLEMENTS IOvenEventSubscriber
VAR
    LastCodeValue : WORD;
END_VAR

METHOD PUBLIC OnOvenEvent
VAR_INPUT
    EventClass : BYTE;
    EventCode : WORD;
    ProfileId : INT;
END_VAR
LastCodeValue := EventCode;
END_METHOD

PUBLIC PROPERTY LastCode : WORD
GET
    LastCode := LastCodeValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Observer: the bus calls every subscriber on each new event, and knows them only as
   IOvenEventSubscriber; it takes up to four. *)
FUNCTION_BLOCK OvenEventBus
VAR
    Subscribers : ARRAY[1..4] OF IOvenEventSubscriber;
    SubscriberCount : INT;
END_VAR

METHOD PUBLIC Subscribe
VAR_INPUT
    Subscriber : IOvenEventSubscriber;
END_VAR
IF SubscriberCount < INT#4 THEN
    SubscriberCount := SubscriberCount + INT#1;
    Subscribers[SubscriberCount] := Subscriber;
END_IF;
END_METHOD

METHOD PUBLIC Publish
VAR_INPUT
    EventClass : BYTE;
    EventCode : WORD;
    ProfileId : INT;
END_VAR
VAR
    Index : INT;
END_VAR
FOR Index := INT#1 TO SubscriberCount DO
    Subscribers[Index].OnOvenEvent(EventClass := EventClass, EventCode := EventCode, ProfileId := ProfileId);
END_FOR;
END_METHOD
END_FUNCTION_BLOCK

(* The oven's zone: the product selects the profile, and the OSCAT OOP library's PidController
   heats the zone to the profile's setpoint (KP 2 % per K, TN 30 s). The overtemperature switch cuts
   the heat while it is open, and each time it opens the bus publishes one event, 16#A601. *)
FUNCTION_BLOCK TunnelOvenController
VAR
    Bread : BreadProfile;
    Pizza : PizzaProfile;
    ActiveProfile : IOvenProfile;
    Zone : PidController;
    Bus : OvenEventBus;
    Historian : OvenHistorianSubscriber;
    Mqtt : OvenMqttSubscriber;
    OvertempEdge : R_TRIG;
    ActiveProfileIdValue : INT;
    ZoneHeatCommandValue : REAL;
    ConveyorSpeedValue : REAL;
    OvertempValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
VAR
    Limits : RealRange;
    Gains : PidGains;
END_VAR
Bus.Subscribe(Subscriber := Historian);
Bus.Subscribe(Subscriber := Mqtt);
ActiveProfile := Bread;
Limits.Low := REAL#0.0;
Limits.High := REAL#100.0;
Gains.Kp := REAL#2.0;
Gains.Tn := REAL#30.0;
Gains.Tv := REAL#0.0;
Zone.Initialize();
Zone.Configure(Gains := Gains, Limits := Limits, SupervisionBand := REAL#0.0, Offset := REAL#0.0);
END_METHOD

METHOD PUBLIC SelectProfile
VAR_INPUT
    ProductId : INT;
END_VAR
IF ProductId = INT#2 THEN
    ActiveProfile := Pizza;
ELSE
    ActiveProfile := Bread;
END_IF;
ActiveProfileIdValue := ActiveProfile.ProfileId;
END_METHOD

METHOD PUBLIC Update : REAL
VAR_INPUT
    ProductId : INT;
    ZoneTemp : REAL;
    Overtemp : BOOL;
END_VAR
SelectProfile(ProductId := ProductId);
ZoneHeatCommandValue := Zone.Update(Actual := ZoneTemp, Target := ActiveProfile.Setpoint);
ConveyorSpeedValue := ActiveProfile.ConveyorSpeed();
OvertempValue := Overtemp;
IF Overtemp THEN
    ZoneHeatCommandValue := REAL#0.0;
END_IF;
OvertempEdge(CLK := Overtemp);
IF OvertempEdge.Q THEN
    Bus.Publish(EventClass := BYTE#3, EventCode := WORD#16#A601, ProfileId := ActiveProfile.ProfileId);
END_IF;
Update := ZoneHeatCommandValue;
END_METHOD

PUBLIC PROPERTY ActiveProfileId : INT
GET
    ActiveProfileId := ActiveProfileIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ZoneHeatCommand : REAL
GET
    ZoneHeatCommand := ZoneHeatCommandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY ConveyorSpeed : REAL
GET
    ConveyorSpeed := ConveyorSpeedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY OvertempActive : BOOL
GET
    OvertempActive := OvertempValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY QualityEventCount : INT
GET
    QualityEventCount := Historian.EventCount;
END_GET
END_PROPERTY

PUBLIC PROPERTY LastEventCode : WORD
GET
    LastEventCode := Mqtt.LastCode;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The oven's program: it sets the oven up in its first scan and passes it the product, the zone
   temperature, in °C, and the overtemperature switch in every scan. *)
PROGRAM Main
VAR
    Oven : TunnelOvenController;
    Configured : BOOL;
    ProductId : INT;
    ZoneTempRaw : INT;
    OvertempInput : BOOL;
    HeatCommandRaw : INT;
    ConveyorSpeedRaw : INT;
    AlarmOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    ActiveProfileId : INT;
    ZoneHeatCommand : REAL;
    ConveyorSpeed : REAL;
    QualityEventCount : INT;
END_VAR

IF NOT Configured THEN
    Oven.Initialize();
    Configured := TRUE;
END_IF;
HeatCommandRaw := REAL_TO_INT(Oven.Update(ProductId := ProductId, ZoneTemp := INT_TO_REAL(ZoneTempRaw), Overtemp := OvertempInput));
ConveyorSpeedRaw := REAL_TO_INT(Oven.ConveyorSpeed);
AlarmOut := Oven.OvertempActive;
ActiveProfileId := Oven.ActiveProfileId;
ZoneHeatCommand := Oven.ZoneHeatCommand;
ConveyorSpeed := Oven.ConveyorSpeed;
QualityEventCount := Oven.QualityEventCount;
END_PROGRAM
