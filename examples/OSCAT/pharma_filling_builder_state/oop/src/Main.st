(* A filling recipe: the volume, the pump's speed and the weight window, and whether it is valid. *)
TYPE FillRecipe :
STRUCT
    VolumeMl : REAL;
    PumpSpeedPct : REAL;
    LowWeightG : REAL;
    HighWeightG : REAL;
    Valid : BOOL;
END_STRUCT
END_TYPE

(* Builder: sets the recipe step by step, and Build checks it: a volume above 0 up to 100 ml, a pump
   speed above 0 up to 100 % and a window whose high limit is above its low one. *)
FUNCTION_BLOCK FillRecipeBuilder
VAR
    Recipe : FillRecipe;
END_VAR

METHOD PUBLIC Reset
Recipe.VolumeMl := REAL#0.0;
Recipe.PumpSpeedPct := REAL#0.0;
Recipe.LowWeightG := REAL#0.0;
Recipe.HighWeightG := REAL#0.0;
Recipe.Valid := FALSE;
END_METHOD

METHOD PUBLIC SetVolume : FillRecipeBuilder
VAR_INPUT
    VolumeMl : REAL;
END_VAR
Recipe.VolumeMl := VolumeMl;
SetVolume := THIS;
END_METHOD

METHOD PUBLIC SetPumpSpeed : FillRecipeBuilder
VAR_INPUT
    PumpSpeedPct : REAL;
END_VAR
Recipe.PumpSpeedPct := PumpSpeedPct;
SetPumpSpeed := THIS;
END_METHOD

METHOD PUBLIC SetWeightWindow : FillRecipeBuilder
VAR_INPUT
    LowWeightG : REAL;
    HighWeightG : REAL;
END_VAR
Recipe.LowWeightG := LowWeightG;
Recipe.HighWeightG := HighWeightG;
SetWeightWindow := THIS;
END_METHOD

METHOD PUBLIC Build : FillRecipe
Recipe.Valid := (Recipe.VolumeMl > REAL#0.0) AND (Recipe.VolumeMl <= REAL#100.0) AND (Recipe.PumpSpeedPct > REAL#0.0) AND (Recipe.PumpSpeedPct <= REAL#100.0) AND (Recipe.HighWeightG > Recipe.LowWeightG);
Build := Recipe;
END_METHOD
END_FUNCTION_BLOCK

(* State: each state answers which state comes next, from the inputs, the time it has been active
   and the recipe; it keeps nothing itself. *)
INTERFACE IFillingState
    PROPERTY StateId : INT
    GET
    END_GET
    END_PROPERTY
    METHOD OnExecute : INT
    VAR_INPUT
        StartCommand : BOOL;
        VialPresent : BOOL;
        NewVial : BOOL;
        FillDone : BOOL;
        WeightG : REAL;
        ResetCommand : BOOL;
        TimeInState : TIME;
        Recipe : FillRecipe;
    END_VAR
    END_METHOD
END_INTERFACE

(* Idle (0): a new vial, a start and a valid recipe begin the fill. *)
FUNCTION_BLOCK IdleFillState IMPLEMENTS IFillingState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    NewVial : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
    TimeInState : TIME;
    Recipe : FillRecipe;
END_VAR
IF StartCommand AND NewVial AND Recipe.Valid THEN
    OnExecute := INT#10;
ELSE
    OnExecute := INT#0;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Prime (10): one scan, then fill. *)
FUNCTION_BLOCK PrimeFillState IMPLEMENTS IFillingState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    NewVial : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
    TimeInState : TIME;
    Recipe : FillRecipe;
END_VAR
OnExecute := INT#20;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#10;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Fill (20): the pump runs until the fill is done; after 5 s without it, a fault. *)
FUNCTION_BLOCK FillState IMPLEMENTS IFillingState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    NewVial : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
    TimeInState : TIME;
    Recipe : FillRecipe;
END_VAR
IF FillDone THEN
    OnExecute := INT#30;
ELSIF TimeInState >= T#5s THEN
    OnExecute := INT#90;
ELSE
    OnExecute := INT#20;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#20;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Check the weight (30): after the scale has settled for 300 ms, inside the window is complete,
   outside is rejected. *)
FUNCTION_BLOCK CheckWeightState IMPLEMENTS IFillingState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    NewVial : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
    TimeInState : TIME;
    Recipe : FillRecipe;
END_VAR
IF TimeInState < T#300ms THEN
    OnExecute := INT#30;
ELSIF WeightG >= Recipe.LowWeightG AND WeightG <= Recipe.HighWeightG THEN
    OnExecute := INT#100;
ELSE
    OnExecute := INT#40;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#30;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Rejected (40): the reject gate stays open until the vial has left. *)
FUNCTION_BLOCK RejectState IMPLEMENTS IFillingState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    NewVial : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
    TimeInState : TIME;
    Recipe : FillRecipe;
END_VAR
IF VialPresent THEN
    OnExecute := INT#40;
ELSE
    OnExecute := INT#0;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#40;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Complete (100): the filler waits until the vial has left, so that no vial is filled twice. *)
FUNCTION_BLOCK CompleteState IMPLEMENTS IFillingState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    NewVial : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
    TimeInState : TIME;
    Recipe : FillRecipe;
END_VAR
IF VialPresent THEN
    OnExecute := INT#100;
ELSE
    OnExecute := INT#0;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#100;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Fault (90): the pump stays off until a reset. *)
FUNCTION_BLOCK FaultFillState IMPLEMENTS IFillingState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    NewVial : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
    TimeInState : TIME;
    Recipe : FillRecipe;
END_VAR
IF ResetCommand THEN
    OnExecute := INT#0;
ELSE
    OnExecute := INT#90;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#90;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The filler: it keeps the current state, the time in it, whether a new vial has arrived (the rising
   edge of VialPresent, used up when its fill begins), and the OSCAT OOP library's DwordCounter for
   the complete and the rejected vials. *)
FUNCTION_BLOCK FillingController
VAR
    Idle : IdleFillState;
    Prime : PrimeFillState;
    Filling : FillState;
    CheckWeight : CheckWeightState;
    Reject : RejectState;
    Complete : CompleteState;
    Fault : FaultFillState;
    Current : IFillingState;
    CurrentStateIdValue : INT;
    CompleteCounter : DwordCounter;
    RejectCounter : DwordCounter;
    RecipeValue : FillRecipe;
    VialEdge : R_TRIG;
    NewVialValue : BOOL;
    InState : TON;
END_VAR

METHOD PUBLIC Initialize
Current := Idle;
CurrentStateIdValue := INT#0;
CompleteCounter.Initialize();
CompleteCounter.Configure(StepSize := DWORD#1, MaxValue := DWORD#16#FFFFFFFF);
RejectCounter.Initialize();
RejectCounter.Configure(StepSize := DWORD#1, MaxValue := DWORD#16#FFFFFFFF);
END_METHOD

METHOD PUBLIC LoadRecipe
VAR_INPUT
    Recipe : FillRecipe;
END_VAR
RecipeValue := Recipe;
END_METHOD

METHOD PUBLIC ResolveState : IFillingState
VAR_INPUT
    NextId : INT;
END_VAR
IF NextId = INT#10 THEN
    ResolveState := Prime;
ELSIF NextId = INT#20 THEN
    ResolveState := Filling;
ELSIF NextId = INT#30 THEN
    ResolveState := CheckWeight;
ELSIF NextId = INT#40 THEN
    ResolveState := Reject;
ELSIF NextId = INT#100 THEN
    ResolveState := Complete;
ELSIF NextId = INT#90 THEN
    ResolveState := Fault;
ELSE
    ResolveState := Idle;
END_IF;
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
END_VAR
VAR
    NextId : INT;
END_VAR
VialEdge(CLK := VialPresent);
IF VialEdge.Q THEN
    NewVialValue := TRUE;
END_IF;
IF NOT VialPresent THEN
    NewVialValue := FALSE;
END_IF;
InState(IN := TRUE, PT := T#1h);
NextId := Current.OnExecute(StartCommand := StartCommand, VialPresent := VialPresent, NewVial := NewVialValue,
                            FillDone := FillDone, WeightG := WeightG, ResetCommand := ResetCommand,
                            TimeInState := InState.ET, Recipe := RecipeValue);
CompleteCounter.Update(Up := NextId = INT#100 AND CurrentStateIdValue <> INT#100, Down := FALSE);
RejectCounter.Update(Up := NextId = INT#40 AND CurrentStateIdValue <> INT#40, Down := FALSE);
IF NextId <> CurrentStateIdValue THEN
    IF NextId = INT#10 THEN
        NewVialValue := FALSE;
    END_IF;
    Current := ResolveState(NextId := NextId);
    CurrentStateIdValue := NextId;
    (* The new state counts its time from 0 in the next scan. *)
    InState(IN := FALSE);
END_IF;
Update := CurrentStateIdValue;
END_METHOD

PUBLIC PROPERTY CurrentStateId : INT
GET
    CurrentStateId := CurrentStateIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY CompleteCount : DWORD
GET
    CompleteCount := CompleteCounter.Count;
END_GET
END_PROPERTY

PUBLIC PROPERTY RejectCount : DWORD
GET
    RejectCount := RejectCounter.Count;
END_GET
END_PROPERTY

PUBLIC PROPERTY RecipeValid : BOOL
GET
    RecipeValid := RecipeValue.Valid;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The filler's program: it builds the recipe, 10 ml at 45 % with a window of 9.8 to 10.2 g, and sets
   the filler up in its first scan; the weight comes in tenths of a gram. *)
PROGRAM Main
VAR
    Builder : FillRecipeBuilder;
    Filler : FillingController;
    Recipe : FillRecipe;
    Configured : BOOL;
    StartCommand : BOOL;
    VialPresent : BOOL;
    FillDone : BOOL;
    ResetCommand : BOOL;
    WeightRaw : INT;
    PumpRunOut : BOOL;
    RejectOut : BOOL;
    FaultOut : BOOL;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    CurrentStateId : INT;
    RejectCount : DWORD;
    RecipeValid : BOOL;
END_VAR

IF NOT Configured THEN
    Filler.Initialize();
    Recipe := Builder.SetVolume(VolumeMl := REAL#10.0).SetPumpSpeed(PumpSpeedPct := REAL#45.0).SetWeightWindow(LowWeightG := REAL#9.8, HighWeightG := REAL#10.2).Build();
    Filler.LoadRecipe(Recipe := Recipe);
    Configured := TRUE;
END_IF;
Filler.Update(StartCommand := StartCommand, VialPresent := VialPresent, FillDone := FillDone,
              WeightG := INT_TO_REAL(WeightRaw) / REAL#10.0, ResetCommand := ResetCommand);
PumpRunOut := Filler.CurrentStateId = INT#20;
RejectOut := Filler.CurrentStateId = INT#40;
FaultOut := Filler.CurrentStateId = INT#90;
CurrentStateId := Filler.CurrentStateId;
RejectCount := Filler.RejectCount;
RecipeValid := Filler.RecipeValid;
END_PROGRAM
