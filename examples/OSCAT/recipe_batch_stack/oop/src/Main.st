(* The recipe override stack: the active recipe starts as the base recipe; an override, on the
   rising edge of ApplyOverride, keeps the active recipe on the OSCAT OOP library's DwordStack16 and
   activates the override, and a rollback, on the rising edge of Rollback, returns to the recipe
   kept last. The stack holds up to 16 recipes to return to and refuses a 17th override. *)
FUNCTION_BLOCK RecipeOverrides
VAR
    Returns : DwordStack16;
    OverrideEdge : R_TRIG;
    RollbackEdge : R_TRIG;
    ActiveValue : DWORD;
    DepthValue : INT;
    RefusedValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
VAR_INPUT
    BaseRecipeId : DWORD;
END_VAR
Returns.Initialize();
ActiveValue := BaseRecipeId;
DepthValue := INT#0;
RefusedValue := FALSE;
END_METHOD

(* A rollback comes before an override in the same scan. *)
METHOD PUBLIC Update
VAR_INPUT
    ApplyOverride : BOOL;
    OverrideRecipeId : DWORD;
    Rollback : BOOL;
END_VAR
OverrideEdge(CLK := ApplyOverride);
RollbackEdge(CLK := Rollback);
IF RollbackEdge.Q THEN
    IF Returns.TryPop() THEN
        ActiveValue := Returns.Value;
        DepthValue := DepthValue - INT#1;
    END_IF;
END_IF;
IF OverrideEdge.Q THEN
    RefusedValue := NOT Returns.Push(Value := ActiveValue);
    IF NOT RefusedValue THEN
        ActiveValue := OverrideRecipeId;
        DepthValue := DepthValue + INT#1;
    END_IF;
END_IF;
END_METHOD

PUBLIC PROPERTY ActiveRecipeId : DWORD
GET
    ActiveRecipeId := ActiveValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY OverrideDepth : INT
GET
    OverrideDepth := DepthValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Refused : BOOL
GET
    Refused := RefusedValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The batch cell's program: it sets the overrides up with the base recipe in its first scan and
   passes them the buttons in every scan. *)
PROGRAM Main
VAR
    Recipes : RecipeOverrides;
    Configured : BOOL;
    ApplyOverride : BOOL;
    OverrideRecipeId : DWORD;
    Rollback : BOOL;
    ActiveRecipeId : DWORD;
END_VAR

IF NOT Configured THEN
    Recipes.Initialize(BaseRecipeId := DWORD#16#A000);
    Configured := TRUE;
END_IF;
Recipes.Update(ApplyOverride := ApplyOverride, OverrideRecipeId := OverrideRecipeId, Rollback := Rollback);
ActiveRecipeId := Recipes.ActiveRecipeId;
END_PROGRAM
