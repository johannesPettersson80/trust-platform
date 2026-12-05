(* Record role: BackwashResult is a deterministic PLC-side record for tests and runtime readers. *)
TYPE BackwashResult :
STRUCT
    LastStep : INT;
    RequiredSeconds : INT;
    ReadyForService : BOOL;
END_STRUCT
END_TYPE

(* Composition role: BaseBackwashTemplate owns the collaborating objects used by this Template Method example. *)
FUNCTION_BLOCK BaseBackwashTemplate
VAR
    LastResult : BackwashResult;
END_VAR

METHOD PUBLIC Initialize
LastResult.LastStep := INT#0;
END_METHOD

METHOD PUBLIC RequiredBackwashSeconds : INT
RequiredBackwashSeconds := INT#300;
END_METHOD

METHOD PUBLIC RinseTurbidityLimit : REAL
RinseTurbidityLimit := REAL#2.0;
END_METHOD

METHOD PUBLIC RunTemplate : BackwashResult
VAR_INPUT
    ElapsedSeconds : INT;
    TurbidityNtu : REAL;
    FlowOk : BOOL;
END_VAR
LastResult.RequiredSeconds := RequiredBackwashSeconds();
IF NOT FlowOk THEN
    LastResult.LastStep := INT#90;
    LastResult.ReadyForService := FALSE;
ELSIF ElapsedSeconds < INT#60 THEN
    LastResult.LastStep := INT#10;
    LastResult.ReadyForService := FALSE;
ELSIF ElapsedSeconds < RequiredBackwashSeconds() THEN
    LastResult.LastStep := INT#20;
    LastResult.ReadyForService := FALSE;
ELSIF TurbidityNtu > RinseTurbidityLimit() THEN
    LastResult.LastStep := INT#30;
    LastResult.ReadyForService := FALSE;
ELSE
    LastResult.LastStep := INT#100;
    LastResult.ReadyForService := TRUE;
END_IF;
RunTemplate := LastResult;
END_METHOD
END_FUNCTION_BLOCK

(* Pattern role: SandFilterBackwash customizes inherited behavior in the Template Method example. *)
FUNCTION_BLOCK SandFilterBackwash EXTENDS BaseBackwashTemplate
METHOD PUBLIC OVERRIDE RequiredBackwashSeconds : INT
RequiredBackwashSeconds := INT#300;
END_METHOD

METHOD PUBLIC OVERRIDE RinseTurbidityLimit : REAL
RinseTurbidityLimit := REAL#2.0;
END_METHOD
END_FUNCTION_BLOCK

(* Pattern role: CarbonFilterBackwash customizes inherited behavior in the Template Method example. *)
FUNCTION_BLOCK CarbonFilterBackwash EXTENDS BaseBackwashTemplate
METHOD PUBLIC OVERRIDE RequiredBackwashSeconds : INT
RequiredBackwashSeconds := INT#420;
END_METHOD

METHOD PUBLIC OVERRIDE RinseTurbidityLimit : REAL
RinseTurbidityLimit := REAL#1.0;
END_METHOD
END_FUNCTION_BLOCK

(* Composition role: BackwashController owns the collaborating objects used by this Template Method example. *)
FUNCTION_BLOCK BackwashController
VAR
    Sand : SandFilterBackwash;
    Carbon : CarbonFilterBackwash;
    TurbidityFilter : Pt1Filter;
    StartEdge : R_TRIG;
    Clock : TON;
    Running : BOOL;
    LastResultValue : BackwashResult;
    FilteredValue : REAL;
END_VAR

METHOD PUBLIC Initialize
Sand.Initialize();
Carbon.Initialize();
TurbidityFilter.Initialize();
TurbidityFilter.Configure(TimeConstant := T#5s, Gain := REAL#1.0);
END_METHOD

(* A start, on the rising edge of StartBackwash, runs the sequence by its own clock; the medium's
   template gets the elapsed time and the turbidity smoothed with 5 s, so that one clear sample does
   not end the rinse. The template's step 100 or 90 ends the run and holds until the next start. *)
METHOD PUBLIC Update : BackwashResult
VAR_INPUT
    FilterType : INT;
    StartBackwash : BOOL;
    TurbidityNtu : REAL;
    FlowOk : BOOL;
END_VAR
VAR
    ElapsedSeconds : INT;
END_VAR
StartEdge(CLK := StartBackwash);
IF StartEdge.Q THEN
    Running := TRUE;
END_IF;
Clock(IN := Running, PT := T#1h);
FilteredValue := TurbidityFilter.Update(Sample := TurbidityNtu);
IF Running THEN
    ElapsedSeconds := DINT_TO_INT(DWORD_TO_DINT(TIME_TO_DWORD(Clock.ET)) / DINT#1000);
    IF FilterType = INT#2 THEN
        LastResultValue := Carbon.RunTemplate(ElapsedSeconds := ElapsedSeconds, TurbidityNtu := FilteredValue, FlowOk := FlowOk);
    ELSE
        LastResultValue := Sand.RunTemplate(ElapsedSeconds := ElapsedSeconds, TurbidityNtu := FilteredValue, FlowOk := FlowOk);
    END_IF;
    IF LastResultValue.LastStep = INT#90 OR LastResultValue.LastStep = INT#100 THEN
        Running := FALSE;
    END_IF;
END_IF;
Update := LastResultValue;
END_METHOD

PUBLIC PROPERTY LastStep : INT
GET
    LastStep := LastResultValue.LastStep;
END_GET
END_PROPERTY

PUBLIC PROPERTY LastRequiredSeconds : INT
GET
    LastRequiredSeconds := LastResultValue.RequiredSeconds;
END_GET
END_PROPERTY

PUBLIC PROPERTY ReadyForService : BOOL
GET
    ReadyForService := LastResultValue.ReadyForService;
END_GET
END_PROPERTY

PUBLIC PROPERTY FilteredTurbidity : REAL
GET
    FilteredTurbidity := FilteredValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The filter's program: it sets the controller up in its first scan and passes it the start
   command, the flow switch and the turbidity, in tenths of an NTU, in every scan. *)
PROGRAM Main
VAR
    Backwash : BackwashController;
    Configured : BOOL;
    FilterType : INT;
    StartBackwash : BOOL;
    FlowOk : BOOL;
    TurbidityRaw : INT;
    Result : BackwashResult;
    BackwashValveOut : BOOL;
    RinseValveOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    LastStep : INT;
    LastRequiredSeconds : INT;
    ReadyForService : BOOL;
END_VAR

IF NOT Configured THEN
    Backwash.Initialize();
    Configured := TRUE;
END_IF;
Result := Backwash.Update(FilterType := FilterType, StartBackwash := StartBackwash, TurbidityNtu := INT_TO_REAL(TurbidityRaw) / REAL#10.0, FlowOk := FlowOk);
BackwashValveOut := Result.LastStep = INT#20;
RinseValveOut := Result.LastStep = INT#30;
LastStep := Backwash.LastStep;
LastRequiredSeconds := Backwash.LastRequiredSeconds;
ReadyForService := Backwash.ReadyForService;
END_PROGRAM
