# Recipe Batch Stack: Overrides That Roll Back

A batch cell runs a base recipe, and operators lay temporary overrides over it, a special run or
an emergency revision, and roll each back when it is done, returning to whatever ran underneath.
Run the classic version, built on OSCAT's `STACK_16`, and the OOP version, built on the OSCAT OOP
library's `DwordStack16`, and watch tests in simulated time lay two overrides and roll them back.
You learn what a stack remembers when it keeps the recipe to return to, why the newest override
rolls back first, and what a rollback with nothing to roll back must do.

## What you learn

- An override keeps the recipe it replaces on the stack; a rollback takes the last one kept and
  makes it active again, so overrides undo in the reverse order of their coming.
- The stack does not hold the active recipe but the ones to return to: the active recipe is
  always known, and an empty stack means the base recipe runs.
- A rollback with nothing to roll back changes nothing, and a 17th override, with the stack of 16
  full, is refused and reported.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/recipe_batch_stack/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/recipe_batch_stack/non-oop
    PASS [1/2] TEST_PROGRAM::RecipeBatchStackClassicReturnsLatestRecipe (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::RecipeBatchStackClassicRollsBackToTheRecipeUnderneath (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5071ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block `ClassicRecipeOverrides`
   starts with the base recipe active and takes the rising edges of `ApplyOverride` and
   `Rollback`:

    ```st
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
    ```

    `OverrideDepth` counts the overrides laid over the base recipe. The input is called
    `ApplyOverride` because `OVERRIDE` is a keyword of IEC 61131-3.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/recipe_batch_stack/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/recipe_batch_stack/oop
    PASS [1/8] TEST_PROGRAM::RecipeBatchStackComponentReturnsLatestRecipe (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::RecipeBatchStackRollsBackInLifoOrder (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::RecipeBatchStackEmptyAfterReset (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::RecipeBatchStackRefusesOverflow (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::RecipeBatchStackPushPopInterleavingKeepsOrder (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::RecipeBatchStackResetClearsResidualState (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::RecipeBatchStackRollsBackToTheRecipeUnderneath (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::RecipeBatchStackRefusesASeventeenthOverride (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (7379ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `RecipeOverrides` does the same with `TryPop` and
   `Push`, which tell it whether the stack was empty or full; `Main` calls
   `Recipes.Initialize(BaseRecipeId := DWORD#16#A000)` in its first scan and `Recipes.Update` in
   every scan.

5. Read `RecipeBatchStackRollsBackToTheRecipeUnderneath` in `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time, one event a cycle: an override to `16#A001` in cycle 2, its button still pressed
   in cycle 3, an override to `16#A002` in cycle 5, and rollbacks in cycles 7, 9 and 11.

## What happened

**Overrides undo in reverse.** The base recipe `16#A000` runs until cycle 2. The override to
`16#A001` keeps `16#A000` on the stack, and the one to `16#A002` keeps `16#A001`: two overrides
deep. The rollback in cycle 7 returns to `16#A001` and the one in cycle 9 to `16#A000`. The rollback
in cycle 11 finds nothing to roll back and leaves `16#A000` running, with no override.

**What the stack keeps.** The second Try-it keeps the override itself instead of the recipe it
replaces: the rollback in cycle 7 returns to `16#A002` (40962) where `16#A001` (40961) was due,
and the full stack's rollback in cycle 35 to recipe 16 instead of 15. The test's messages show the
recipe numbers in decimal.

**Nothing to roll back.** The first Try-it drops the check for an empty stack: `STACK_16` ignores
the read, but the depth goes to -1, and the cell would show an override that does not exist.

**A full stack.** In `RecipeBatchStackRefusesASeventeenthOverride`, overrides to recipes 1 to 16
fill the stack, the 17th is refused with recipe 16 still active, and a rollback returns to
recipe 15.

```mermaid
sequenceDiagram
    participant Main
    participant R as Recipes (RecipeOverrides)
    participant S as Returns (DwordStack16)
    Main->>R: Update(ApplyOverride, OverrideRecipeId, Rollback)
    R->>S: TryPop(), on the rising edge of Rollback
    S-->>R: the recipe to return to, or FALSE when empty
    R->>S: Push(the active recipe), on the rising edge of ApplyOverride
    S-->>R: FALSE when full
```

## Try it yourself

- Roll back without checking for an empty stack: in `non-oop/src/Main.st`, change
  `IF RollbackEdge.Q AND NOT Returns.EMPTY THEN` to `IF RollbackEdge.Q THEN` and run the classic
  tests again:

    ```bash
    trust-dev test --project examples/OSCAT/recipe_batch_stack/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::RecipeBatchStackClassicRollsBackToTheRecipeUnderneath src/Tests.st:46 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0, actual -1 (cycle 11, t = T#1s)
    1 passed, 1 failed, 0 errors (5199ms)
    ```

    The depth goes below zero. Change it back afterwards.
- Keep the override instead of the recipe it replaces: in `oop/src/Main.st`, change
  `RefusedValue := NOT Returns.Push(Value := ActiveValue);` to
  `RefusedValue := NOT Returns.Push(Value := OverrideRecipeId);` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/recipe_batch_stack/oop
    ```

    ```text
    FAIL [7/8] TEST_PROGRAM::RecipeBatchStackRollsBackToTheRecipeUnderneath src/Tests.st:172 [0ms]
        reason   : ASSERT_EQUAL failed: expected 40961, actual 40962 (cycle 7, t = T#600ms)
    FAIL [8/8] TEST_PROGRAM::RecipeBatchStackRefusesASeventeenthOverride src/Tests.st:208 [0ms]
        reason   : ASSERT_EQUAL failed: expected 15, actual 16 (cycle 35, t = T#3400ms)
    6 passed, 2 failed, 0 errors (7361ms)
    ```

    A rollback now returns to the override it should undo. Change it back afterwards.
- Let a rollback of the last override also report that the base recipe runs again, and work out in
  which cycle of the first test it would turn on.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  overrides hold a stack and two edge detectors.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: inputs bound to an HMI (the programs keep the buttons as
  variables), the recipes' parameters themselves, a check that a recipe may be laid over another,
  and keeping the overrides through a power cut.
- When not to use this: overrides that must be undone in any order, which want a list, not a
  stack.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the overrides and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds inputs
  or outputs.
