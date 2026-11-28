(* The classic recipe override stack: one function block. The active recipe starts as the base
   recipe; an override, on the rising edge of ApplyOverride, keeps the active recipe on OSCAT's
   STACK_16 and activates OverrideRecipeId, and a rollback, on the rising edge of Rollback, returns
   to the recipe kept last. The stack holds up to 16 recipes to return to. *)
FUNCTION_BLOCK ClassicRecipeOverrides
VAR_INPUT
    BaseRecipeId : DWORD := DWORD#16#A000;
    ApplyOverride : BOOL;
    OverrideRecipeId : DWORD;
    Rollback : BOOL;
END_VAR
VAR_OUTPUT
    ActiveRecipeId : DWORD;
    OverrideDepth : INT;
    Refused : BOOL;
END_VAR
VAR
    Returns : STACK_16;
    OverrideEdge : R_TRIG;
    RollbackEdge : R_TRIG;
    Started : BOOL;
END_VAR

IF NOT Started THEN
    Returns(DIN := DWORD#0, E := TRUE, RD := FALSE, WD := FALSE, RST := TRUE);
    ActiveRecipeId := BaseRecipeId;
    Started := TRUE;
END_IF;
OverrideEdge(CLK := ApplyOverride);
RollbackEdge(CLK := Rollback);
IF RollbackEdge.Q AND NOT Returns.EMPTY THEN
    Returns(DIN := DWORD#0, E := TRUE, RD := TRUE, WD := FALSE, RST := FALSE);
    ActiveRecipeId := Returns.DOUT;
    OverrideDepth := OverrideDepth - 1;
END_IF;
IF OverrideEdge.Q THEN
    Refused := Returns.FULL;
    IF NOT Returns.FULL THEN
        Returns(DIN := ActiveRecipeId, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
        ActiveRecipeId := OverrideRecipeId;
        OverrideDepth := OverrideDepth + 1;
    END_IF;
END_IF;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Recipes : ClassicRecipeOverrides;
    ApplyOverride : BOOL;
    OverrideRecipeId : DWORD;
    Rollback : BOOL;
    ActiveRecipeId : DWORD;
END_VAR

Recipes(ApplyOverride := ApplyOverride, OverrideRecipeId := OverrideRecipeId, Rollback := Rollback);
ActiveRecipeId := Recipes.ActiveRecipeId;
END_PROGRAM
