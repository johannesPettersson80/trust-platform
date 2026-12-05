(* What a reader of the reactor sees in one record. *)
TYPE BatchSnapshot :
STRUCT
    RecipeId : INT;
    State : INT;
    SequenceStep : INT;
    AlarmActive : BOOL;
    AlarmCode : DWORD;
    BatchComplete : BOOL;
END_STRUCT
END_TYPE

(* A recipe's procedure as the reactor sees it: its step, its temperature and agitator speed, and
   whether it heats, holds, cools or is done. *)
INTERFACE IBatchSequencer EXTENDS IComponent
    PROPERTY NameId : INT
    GET
    END_GET
    END_PROPERTY

    PROPERTY SequenceStep : INT
    GET
    END_GET
    END_PROPERTY

    PROPERTY TargetTemperature : REAL
    GET
    END_GET
    END_PROPERTY

    PROPERTY AgitatorSpeed : REAL
    GET
    END_GET
    END_PROPERTY

    PROPERTY Heating : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY Holding : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY Cooling : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY Done : BOOL
    GET
    END_GET
    END_PROPERTY

    METHOD ExecuteStep : INT
    VAR_INPUT
        ProductTemp : REAL;
        PH : REAL;
        SampleOk : BOOL;
    END_VAR
    END_METHOD
END_INTERFACE

(* The template of every recipe's procedure, ExecuteStep, called once per scan of a batch. Its steps,
   numbered from the recipe, 110 to 160 for recipe 1: x10 charge, until ReadyToHeat; x20 heat; x30 hold,
   for HoldTime while the product is within 2 K of TargetTemp; x40 sample, until the sample is released
   and SampleAccepted; x50 cool, to 40 °C; x60 done. A recipe overrides only the methods it needs. *)
FUNCTION_BLOCK RecipeSequencer IMPLEMENTS IBatchSequencer
VAR
    ReadyValue : BOOL;
    ErrorValue : BOOL;
    ErrorIdValue : WORD;
    StatusValue : BYTE;
    StepValue : INT;
    Hold : TON;
END_VAR

METHOD PUBLIC Initialize
ReadyValue := TRUE;
Reset();
END_METHOD

(* Back to the first step, for a new batch. *)
METHOD PUBLIC Reset
StepValue := RecipeNumber() * INT#100 + INT#10;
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

METHOD PUBLIC RecipeNumber : INT
RecipeNumber := INT#0;
END_METHOD

METHOD PUBLIC TargetTemp : REAL
TargetTemp := REAL#20.0;
END_METHOD

METHOD PUBLIC HoldTime : TIME
HoldTime := T#0s;
END_METHOD

METHOD PUBLIC AgitatorPercent : REAL
AgitatorPercent := REAL#0.0;
END_METHOD

(* Whether the charge is ready to heat; every recipe is, unless it says otherwise. *)
METHOD PUBLIC ReadyToHeat : BOOL
VAR_INPUT
    PH : REAL;
END_VAR
ReadyToHeat := TRUE;
END_METHOD

(* Whether a released sample is good; every recipe's is, unless it says otherwise. *)
METHOD PUBLIC SampleAccepted : BOOL
VAR_INPUT
    PH : REAL;
END_VAR
SampleAccepted := TRUE;
END_METHOD

METHOD PUBLIC ExecuteStep : INT
VAR_INPUT
    ProductTemp : REAL;
    PH : REAL;
    SampleOk : BOOL;
END_VAR
VAR
    Phase : INT;
END_VAR
Phase := StepValue MOD INT#100;
Hold(IN := (Phase = INT#30) AND (ProductTemp >= TargetTemp() - REAL#2.0), PT := HoldTime());
IF (Phase = INT#10) AND ReadyToHeat(PH := PH) THEN
    StepValue := StepValue + INT#10;
ELSIF (Phase = INT#20) AND (ProductTemp >= TargetTemp() - REAL#1.0) THEN
    StepValue := StepValue + INT#10;
ELSIF (Phase = INT#30) AND Hold.Q THEN
    StepValue := StepValue + INT#10;
ELSIF (Phase = INT#40) AND SampleOk AND SampleAccepted(PH := PH) THEN
    StepValue := StepValue + INT#10;
ELSIF (Phase = INT#50) AND (ProductTemp <= REAL#40.0) THEN
    StepValue := StepValue + INT#10;
END_IF;
ExecuteStep := StepValue;
END_METHOD

PUBLIC PROPERTY NameId : INT
GET
    NameId := RecipeNumber();
END_GET
END_PROPERTY

PUBLIC PROPERTY SequenceStep : INT
GET
    SequenceStep := StepValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY TargetTemperature : REAL
GET
    TargetTemperature := TargetTemp();
END_GET
END_PROPERTY

PUBLIC PROPERTY AgitatorSpeed : REAL
GET
    AgitatorSpeed := AgitatorPercent();
END_GET
END_PROPERTY

PUBLIC PROPERTY Heating : BOOL
GET
    Heating := StepValue MOD INT#100 = INT#20;
END_GET
END_PROPERTY

PUBLIC PROPERTY Holding : BOOL
GET
    Holding := (StepValue MOD INT#100 = INT#30) OR (StepValue MOD INT#100 = INT#40);
END_GET
END_PROPERTY

PUBLIC PROPERTY Cooling : BOOL
GET
    Cooling := StepValue MOD INT#100 = INT#50;
END_GET
END_PROPERTY

PUBLIC PROPERTY Done : BOOL
GET
    Done := StepValue MOD INT#100 = INT#60;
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

(* Recipe 1, acid: 55 °C held 20 s, agitator 60 %, and the charge must bring the pH below 6.8 first. *)
FUNCTION_BLOCK AcidSequencer EXTENDS RecipeSequencer

METHOD PUBLIC OVERRIDE RecipeNumber : INT
RecipeNumber := INT#1;
END_METHOD

METHOD PUBLIC OVERRIDE TargetTemp : REAL
TargetTemp := REAL#55.0;
END_METHOD

METHOD PUBLIC OVERRIDE HoldTime : TIME
HoldTime := T#20s;
END_METHOD

METHOD PUBLIC OVERRIDE AgitatorPercent : REAL
AgitatorPercent := REAL#60.0;
END_METHOD

METHOD PUBLIC OVERRIDE ReadyToHeat : BOOL
VAR_INPUT
    PH : REAL;
END_VAR
ReadyToHeat := PH < REAL#6.8;
END_METHOD
END_FUNCTION_BLOCK

(* Recipe 2, polymer: 72 °C held 30 s, agitator 80 %, and the sample must show a pH of at least 6.5. *)
FUNCTION_BLOCK PolymerSequencer EXTENDS RecipeSequencer

METHOD PUBLIC OVERRIDE RecipeNumber : INT
RecipeNumber := INT#2;
END_METHOD

METHOD PUBLIC OVERRIDE TargetTemp : REAL
TargetTemp := REAL#72.0;
END_METHOD

METHOD PUBLIC OVERRIDE HoldTime : TIME
HoldTime := T#30s;
END_METHOD

METHOD PUBLIC OVERRIDE AgitatorPercent : REAL
AgitatorPercent := REAL#80.0;
END_METHOD

METHOD PUBLIC OVERRIDE SampleAccepted : BOOL
VAR_INPUT
    PH : REAL;
END_VAR
SampleAccepted := PH >= REAL#6.5;
END_METHOD
END_FUNCTION_BLOCK

(* Recipe 3, base wash: 35 °C held 10 s, agitator 40 %. *)
FUNCTION_BLOCK BaseWashSequencer EXTENDS RecipeSequencer

METHOD PUBLIC OVERRIDE RecipeNumber : INT
RecipeNumber := INT#3;
END_METHOD

METHOD PUBLIC OVERRIDE TargetTemp : REAL
TargetTemp := REAL#35.0;
END_METHOD

METHOD PUBLIC OVERRIDE HoldTime : TIME
HoldTime := T#10s;
END_METHOD

METHOD PUBLIC OVERRIDE AgitatorPercent : REAL
AgitatorPercent := REAL#40.0;
END_METHOD
END_FUNCTION_BLOCK

(* Hands out the procedure of a recipe, at its first step; an unknown recipe is flagged. *)
FUNCTION_BLOCK SequencerFactory
VAR
    Acid : AcidSequencer;
    Polymer : PolymerSequencer;
    BaseWash : BaseWashSequencer;
    InvalidRecipeValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
Acid.Initialize();
Polymer.Initialize();
BaseWash.Initialize();
InvalidRecipeValue := FALSE;
END_METHOD

METHOD PUBLIC Build : IBatchSequencer
VAR_INPUT
    RecipeId : INT;
END_VAR
InvalidRecipeValue := FALSE;
CASE RecipeId OF
    1:
        Acid.Reset();
        Build := Acid;
    2:
        Polymer.Reset();
        Build := Polymer;
    3:
        BaseWash.Reset();
        Build := BaseWash;
ELSE
    InvalidRecipeValue := TRUE;
    Build := Acid;
END_CASE;
END_METHOD

PUBLIC PROPERTY InvalidRecipe : BOOL
GET
    InvalidRecipe := InvalidRecipeValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The reactor, the equipment: it starts the procedure the factory builds for the selected recipe, runs
   it once per scan, and works the equipment from its steps: full steam to heat, the OSCAT OOP
   library's PiController to hold, full cooling to cool, the agitator at the recipe's speed. An abort,
   a lost emergency stop or a breached pressure relief, an open lid during a batch or at a start, a
   product above 95 °C, or an unknown recipe is an alarm: steam and agitator stop and the cooling opens
   fully, until a reset once the cause has gone. A reset never starts a batch; that takes a new press
   of start. *)
FUNCTION_BLOCK BatchReactor
VAR
    Factory : SequencerFactory;
    ActiveSequencer : IBatchSequencer;
    Heating : PiController;
    StartEdge : R_TRIG;
    StateValue : INT;
    StepValue : INT;
    RecipeIdValue : INT;
    AlarmCodeValue : DWORD;
    SteamValveValue : REAL;
    CoolingValveValue : REAL;
    AgitatorSpeedValue : REAL;
    SnapshotValue : BatchSnapshot;
END_VAR

METHOD PUBLIC Initialize
VAR
    Gains : PiGains;
    Limits : RealRange;
END_VAR
Factory.Initialize();
ActiveSequencer := Factory.Build(RecipeId := INT#1);
Heating.Initialize();
Gains.Kp := REAL#10.0;
Gains.Ki := REAL#1.0;
Limits.Low := REAL#0.0;
Limits.High := REAL#100.0;
Heating.Configure(Gains := Gains, Limits := Limits, SupervisionBand := REAL#0.0, Offset := REAL#0.0);
StateValue := INT#0;
StepValue := INT#0;
RecipeIdValue := INT#0;
AlarmCodeValue := DWORD#0;
END_METHOD

METHOD PRIVATE RaiseAlarm
VAR_INPUT
    Code : DWORD;
END_VAR
StateValue := INT#900;
AlarmCodeValue := Code;
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    StartCommand : BOOL;
    AbortCommand : BOOL;
    LidClosedA : BOOL;
    LidClosedB : BOOL;
    EStopHealthy : BOOL;
    PressureReliefIntact : BOOL;
    AlarmReset : BOOL;
    RecipeId : INT;
    ProductTemp : REAL;
    PH : REAL;
    SampleOk : BOOL;
END_VAR
VAR
    LidsClosed : BOOL;
    Holding : BOOL;
    ControllerOutput : REAL;
END_VAR
StartEdge(CLK := StartCommand);
LidsClosed := LidClosedA AND LidClosedB;
IF StateValue <> INT#900 THEN
    IF AbortCommand OR NOT EStopHealthy OR NOT PressureReliefIntact THEN
        RaiseAlarm(Code := DWORD#16#A001);
    ELSIF NOT LidsClosed AND ((StateValue = INT#100) OR StartEdge.Q) THEN
        RaiseAlarm(Code := DWORD#16#A002);
    ELSIF ProductTemp > REAL#95.0 THEN
        RaiseAlarm(Code := DWORD#16#A003);
    END_IF;
END_IF;
CASE StateValue OF
    0:
        IF StartEdge.Q THEN
            ActiveSequencer := Factory.Build(RecipeId := RecipeId);
            IF Factory.InvalidRecipe THEN
                RaiseAlarm(Code := DWORD#16#B001);
            ELSE
                RecipeIdValue := RecipeId;
                StepValue := ActiveSequencer.SequenceStep;
                StateValue := INT#100;
            END_IF;
        END_IF;
    100:
        StepValue := ActiveSequencer.ExecuteStep(ProductTemp := ProductTemp, PH := PH, SampleOk := SampleOk);
        IF ActiveSequencer.Done THEN
            StateValue := INT#800;
        END_IF;
    800:
        IF NOT StartCommand THEN
            StateValue := INT#0;
        END_IF;
    900:
        IF AlarmReset AND NOT AbortCommand AND EStopHealthy AND PressureReliefIntact AND LidsClosed AND (ProductTemp <= REAL#95.0) THEN
            StateValue := INT#0;
            AlarmCodeValue := DWORD#0;
        END_IF;
END_CASE;
Holding := (StateValue = INT#100) AND ActiveSequencer.Holding;
IF NOT Holding THEN
    (* The controller takes a reset in its next Update: reset it in every scan it does not hold, so that
       the first scan of a hold computes afresh. *)
    Heating.Reset();
END_IF;
ControllerOutput := Heating.Update(Actual := ProductTemp, Target := ActiveSequencer.TargetTemperature);
IF (StateValue = INT#100) AND ActiveSequencer.Heating THEN
    SteamValveValue := REAL#100.0;
ELSIF Holding THEN
    SteamValveValue := ControllerOutput;
ELSE
    SteamValveValue := REAL#0.0;
END_IF;
IF ((StateValue = INT#100) AND ActiveSequencer.Cooling) OR (StateValue = INT#900) THEN
    CoolingValveValue := REAL#100.0;
ELSE
    CoolingValveValue := REAL#0.0;
END_IF;
IF StateValue = INT#100 THEN
    AgitatorSpeedValue := ActiveSequencer.AgitatorSpeed;
ELSE
    AgitatorSpeedValue := REAL#0.0;
END_IF;
Update := StateValue;
END_METHOD

METHOD PUBLIC Snapshot : BatchSnapshot
SnapshotValue.RecipeId := RecipeIdValue;
SnapshotValue.State := StateValue;
SnapshotValue.SequenceStep := StepValue;
SnapshotValue.AlarmActive := StateValue = INT#900;
SnapshotValue.AlarmCode := AlarmCodeValue;
SnapshotValue.BatchComplete := StateValue = INT#800;
Snapshot := SnapshotValue;
END_METHOD

PUBLIC PROPERTY State : INT
GET
    State := StateValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY SequenceStep : INT
GET
    SequenceStep := StepValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RecipeId : INT
GET
    RecipeId := RecipeIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY SteamValve : REAL
GET
    SteamValve := SteamValveValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY CoolingValve : REAL
GET
    CoolingValve := CoolingValveValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY AgitatorSpeed : REAL
GET
    AgitatorSpeed := AgitatorSpeedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY BatchComplete : BOOL
GET
    BatchComplete := StateValue = INT#800;
END_GET
END_PROPERTY

PUBLIC PROPERTY AlarmActive : BOOL
GET
    AlarmActive := StateValue = INT#900;
END_GET
END_PROPERTY

PUBLIC PROPERTY AlarmCode : DWORD
GET
    AlarmCode := AlarmCodeValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The reactor's program: it sets the reactor up in its first scan; the commands, contacts and
   measurements come from the inputs, the temperature in tenths of a degree and the pH in hundredths,
   and the valves and the agitator go to the outputs in percent. *)
PROGRAM Main
VAR
    Reactor : BatchReactor;
    Initialized : BOOL;
    StartCommand : BOOL;
    AbortCommand : BOOL;
    LidClosedA : BOOL;
    LidClosedB : BOOL;
    EStopHealthy : BOOL;
    PressureReliefIntact : BOOL;
    SampleOk : BOOL;
    AlarmReset : BOOL;
    RecipeIdRaw : INT;
    ProductTempRaw : INT;
    PhRaw : INT;
    SteamValveRaw : INT;
    CoolingValveRaw : INT;
    AgitatorSpeedRaw : INT;
    BatchCompleteOut : BOOL;
    AlarmOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    State : INT;
    RecipeId : INT;
    BatchComplete : BOOL;
END_VAR

IF NOT Initialized THEN
    Reactor.Initialize();
    Initialized := TRUE;
END_IF;
Reactor.Update(StartCommand := StartCommand, AbortCommand := AbortCommand, LidClosedA := LidClosedA, LidClosedB := LidClosedB,
               EStopHealthy := EStopHealthy, PressureReliefIntact := PressureReliefIntact, AlarmReset := AlarmReset, RecipeId := RecipeIdRaw,
               ProductTemp := INT_TO_REAL(ProductTempRaw) / REAL#10.0, PH := INT_TO_REAL(PhRaw) / REAL#100.0, SampleOk := SampleOk);
SteamValveRaw := REAL_TO_INT(Reactor.SteamValve);
CoolingValveRaw := REAL_TO_INT(Reactor.CoolingValve);
AgitatorSpeedRaw := REAL_TO_INT(Reactor.AgitatorSpeed);
BatchCompleteOut := Reactor.BatchComplete;
AlarmOut := Reactor.AlarmActive;
State := Reactor.State;
RecipeId := Reactor.RecipeId;
BatchComplete := Reactor.BatchComplete;
END_PROGRAM
