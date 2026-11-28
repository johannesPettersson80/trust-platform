TEST_PROGRAM RecipeBatchStackClassicReturnsLatestRecipe
VAR
    RecipeStack : STACK_16;
END_VAR

RecipeStack(DIN := DWORD#0, E := TRUE, RD := FALSE, WD := FALSE, RST := TRUE);
RecipeStack(DIN := DWORD#16#A001, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
RecipeStack(DIN := DWORD#16#A002, E := TRUE, RD := FALSE, WD := TRUE, RST := FALSE);
RecipeStack(DIN := DWORD#0, E := TRUE, RD := TRUE, WD := FALSE, RST := FALSE);

ASSERT_EQUAL(EXPECTED := DWORD#16#A002, ACTUAL := RecipeStack.DOUT);
END_TEST_PROGRAM

(* A batch run in simulated time, one event a cycle of 100 ms: the cell runs base recipe 16#A000, an
   override to 16#A001 comes in cycle 2 with its button still pressed in cycle 3, an override to
   16#A002 in cycle 5, and rollbacks in cycles 7, 9 and 11. The active recipe goes 16#A000, 16#A001,
   16#A002, back to 16#A001 and back to 16#A000, and the last rollback finds nothing to roll back and
   leaves 16#A000 with no override. Catches an override taken in every scan its button is held, a
   rollback that returns to the override itself instead of the recipe under it, and a depth that
   goes below zero. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM RecipeBatchStackClassicRollsBackToTheRecipeUnderneath
VAR
    Recipes : ClassicRecipeOverrides;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Recipes(ApplyOverride := Cycle = 2 OR Cycle = 3 OR Cycle = 5,
        OverrideRecipeId := SEL(G := Cycle >= 5, IN0 := DWORD#16#A001, IN1 := DWORD#16#A002),
        Rollback := Cycle = 7 OR Cycle = 9 OR Cycle = 11);
IF Cycle = 1 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#A000, ACTUAL := Recipes.ActiveRecipeId);
ELSIF Cycle = 3 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#A001, ACTUAL := Recipes.ActiveRecipeId);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Recipes.OverrideDepth);
ELSIF Cycle = 5 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#A002, ACTUAL := Recipes.ActiveRecipeId);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Recipes.OverrideDepth);
ELSIF Cycle = 7 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#A001, ACTUAL := Recipes.ActiveRecipeId);
ELSIF Cycle = 9 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#A000, ACTUAL := Recipes.ActiveRecipeId);
ELSIF Cycle = 11 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#16#A000, ACTUAL := Recipes.ActiveRecipeId);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Recipes.OverrideDepth);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
