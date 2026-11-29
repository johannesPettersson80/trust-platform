# Pharma Filling: Each Vial Once, Weighed When the Scale Has Settled

A vial filler doses a liquid into one vial at a time and checks its weight before the vial moves
on: inside the recipe's window it is complete, outside it is rejected. Run the classic version, one
function block with a `CASE` over the states, and the OOP version, in which a builder makes the
recipe and each state is an object, and watch tests in simulated time fill vials at the task's
50 ms. You learn why the filler waits for a new vial, why the weight waits for the scale, and why a
fill that never ends needs a timeout.

## What you learn

- A fill starts only for a new vial, one whose arrival the filler has seen, and the filler waits
  until a finished vial has left: this example filled the same vial again while the start was on.
- The weight is taken 300 ms after the fill, once the scale has settled, not in the scan the fill
  ends.
- A fill that has not finished after 5 s stops the pump in a fault, which holds until a reset.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/pharma_filling_builder_state/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/pharma_filling_builder_state/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicFillerFillsEachVialOnce (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicFillerFaultsWhenAFillTakesTooLong (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6218ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicFillingController` notes a new vial on
   the rising edge of `VialPresent`, and starts only for one:

    ```st
    0:
        IF StartCommand AND NewVial AND RecipeValid THEN
            NextId := INT#10;
            NewVial := FALSE;
        END_IF;
    ```

    The states are numbered: idle 0, prime 10, fill 20 with the pump running, check 30, rejected 40
    with the reject gate open, complete 100 and fault 90. A `TON` restarted at each change of state
    gives the time in the state, for the 300 ms of the scale and the 5 s of the fill.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/pharma_filling_builder_state/oop
    ```

    ```text
    Running 7 ST test(s) in examples/OSCAT/pharma_filling_builder_state/oop
    PASS [1/7] TEST_PROGRAM::FillerFillsEachVialOnce (src/Tests.st) [0ms]
    PASS [2/7] TEST_PROGRAM::FillerFaultsWhenAFillTakesTooLong (src/Tests.st) [0ms]
    PASS [3/7] TEST_PROGRAM::FillRecipeBuilderRejectsInvalidRecipe (src/Tests.st) [0ms]
    PASS [4/7] TEST_PROGRAM::FillRecipeBuilderBoundaryValidation (src/Tests.st) [0ms]
    PASS [5/7] TEST_PROGRAM::FillerHoldsAtIdleWhenRecipeInvalid (src/Tests.st) [0ms]
    PASS [6/7] TEST_PROGRAM::FillRecipeBuilderResetClearsState (src/Tests.st) [0ms]
    PASS [7/7] TEST_PROGRAM::FillingStatesAreStatelessOracles (src/Tests.st) [0ms]
    7 passed, 0 failed, 0 errors (7903ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `FillRecipeBuilder` sets the recipe step by step, and
   `Build` checks it. Each state implements `IFillingState` and answers which state comes next from
   the inputs, the time it has been active and the recipe; it keeps nothing itself. The check of
   the weight waits for the scale:

    ```st
    IF TimeInState < T#300ms THEN
        OnExecute := INT#30;
    ELSIF WeightG >= Recipe.LowWeightG AND WeightG <= Recipe.HighWeightG THEN
        OnExecute := INT#100;
    ELSE
        OnExecute := INT#40;
    END_IF;
    ```

    `FillingController` keeps the current state, the time in it, the new vial, and the OSCAT OOP
    library's `DwordCounter` for the complete and the rejected vials. `Main` builds the recipe and
    sets the filler up in its first scan.

5. Read `FillerFillsEachVialOnce` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#50ms'}` and `TEST_FINISHED()` it runs for 110 cycles, 5.5 s of
   simulated time, with the start held on throughout.

## What happened

**A good vial.** A vial arrives in cycle 2 and is primed; it fills from cycle 3, the fill is done
in cycle 30, and in cycle 37, after the scale's 300 ms, its 10.0 g is inside the window of 9.8 to
10.2 g: complete. It stays complete, start or not, until it leaves in cycle 50. This example's OOP
version used to start again as soon as a finished vial and the start were there, and filled it a
second time, which its tests called restart-friendly; its classic version never left the complete
or rejected state at all.

**A light vial.** The second vial arrives in cycle 60, fills from cycle 61, is done in cycle 80,
and its 9.5 g is outside the window in cycle 87: rejected, with the gate open until it leaves in
cycle 110. The weight was never taken in the scan the fill ended: in cycle 36 the filler is still
waiting for the scale.

**A fill that never ends.** In the second test the fill never reports done: the pump runs from
cycle 3, and when the fill has run for 5 s, in cycle 104, the filler stops it in a fault. A reset in
cycle 120 returns it to idle, and the vial, still there, is not filled again. The first Try-it lets
any vial that is there start a fill, and the same vial fills again after the reset. This example's
fault state existed, but nothing ever entered it, and its program set the filler up again in every
scan, so it never got past the first step.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Prime: new vial, start, valid recipe
    Prime --> Fill
    Fill --> Check: fill done
    Fill --> Fault: 5 s without done
    Check --> Complete: 300 ms, inside the window
    Check --> Rejected: 300 ms, outside the window
    Complete --> Idle: vial left
    Rejected --> Idle: vial left
    Fault --> Idle: reset
```

## Try it yourself

- Let any classic vial start a fill: in `non-oop/src/Main.st`, change
  `IF StartCommand AND NewVial AND RecipeValid THEN` to
  `IF StartCommand AND VialPresent AND RecipeValid THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/pharma_filling_builder_state/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ClassicFillerFaultsWhenAFillTakesTooLong src/Tests.st:66 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0, actual 20 (cycle 130, t = T#6450ms)
    1 passed, 1 failed, 0 errors (6154ms)
    ```

    After the reset the filler fills the same vial again. Change it back afterwards.
- Give the OOP fill ten times as long: in `oop/src/Main.st`, change
  `ELSIF TimeInState >= T#5s THEN` to `ELSIF TimeInState >= T#50s THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/pharma_filling_builder_state/oop
    ```

    ```text
    FAIL [2/7] TEST_PROGRAM::FillerFaultsWhenAFillTakesTooLong src/Tests.st:71 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 104, t = T#5150ms)
    FAIL [7/7] TEST_PROGRAM::FillingStatesAreStatelessOracles src/Tests.st:202 [0ms]
        reason   : ASSERT_EQUAL failed: expected 90, actual 20
    5 passed, 2 failed, 0 errors (7956ms)
    ```

    The pump runs on into a vial that should long be full. Change it back afterwards.
- Work out in which cycle a vial would be judged if the scale needed 500 ms, then change the
  settling time and the test to match.

## Reference

- Patterns used: [builder](../../../docs/guides/oop-concepts-in-st.md#builder) and
  [state](../../../docs/guides/oop-concepts-in-st.md#state), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: the dosing itself (the pump runs at the recipe's speed until the
  filler reports done), a tare of the empty vial, an audit trail of each vial's weight, which a
  pharmaceutical line keeps under its regulations, and the conveyor that brings and takes the
  vials.
- When not to use this: a filler whose supplier delivers the dosing and checkweighing control, or
  a line that weighs every vial on a separate checkweigher.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the recipe, the builder, the states, the controller and `Main`, and `oop/src/Tests.st`, the OOP
  project. The OOP project's `io.toml` declares a Modbus TCP device at `127.0.0.1:1506` and an MQTT
  broker at `127.0.0.1:1883`, and its safe state stops the pump and drops the reject; its `runtime.toml` starts an OPC UA
  server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Filler.StartCommand` | `%IX0.0` | IN |
| `Filler.VialPresent` | `%IX0.1` | IN |
| `Filler.FillDone` | `%IX0.2` | IN |
| `Filler.ResetCommand` | `%IX0.3` | IN |
| `Filler.WeightRaw` | `%IW2` | IN |
| `Filler.PumpRunOut` | `%QX0.0` | OUT |
| `Filler.RejectOut` | `%QX0.1` | OUT |
| `Filler.FaultOut` | `%QX0.2` | OUT |
