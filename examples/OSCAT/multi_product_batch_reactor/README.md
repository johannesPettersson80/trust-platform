# Batch Reactor: One Procedure, Three Recipes

A batch reactor makes one product at a time from a recipe: it charges, heats, holds the temperature,
waits for the laboratory's sample, and cools. Run the classic version, one function block with a
step number, and the OOP version. There a recipe's procedure is a template method whose recipes
override only their own numbers and checks, a factory builds it, and the reactor works the steam,
the cooling and the agitator from its steps. Then watch tests in simulated time run an acid batch,
check a polymer sample and raise alarms. You learn how a template method keeps one procedure for
every recipe, why the reactor and not the recipe works the valves, and why a reset never starts a
batch.

## What you learn

- Every recipe follows the same steps: charge, heat, hold, sample, cool. The OOP version writes them
  once, in `RecipeSequencer.ExecuteStep`. Each recipe overrides only its temperature, hold, agitator
  speed and its own checks: the acid charge must bring the pH below 6.8 before it heats, and the
  polymer sample must show a pH of at least 6.5. This example had three separate sequencers whose
  steps waited on meaningless conditions, such as a controller output of at least 0, and its check
  for a complete batch passed the polymer and base-wash batches at their first step.
- The reactor works the equipment from the step: full steam to heat, a PI controller to hold, full
  cooling to cool, the agitator at the recipe's speed. This example bound a steam valve, a cooling
  valve and an agitator and wrote none of them, and its program fixed the hold and the sample at
  TRUE.
- An alarm stops steam and agitator and opens the cooling fully until a reset once its cause has gone.
  A new batch needs a new press of start and begins at the recipe's first step. This example's
  program set the reactor up again in every scan, so no batch ever got past its start, and its
  factory handed a recipe out at the step where its last batch had ended.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/multi_product_batch_reactor/non-oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/multi_product_batch_reactor/non-oop
    PASS [1/3] TEST_PROGRAM::ClassicReactorRunsAnAcidBatch (src/Tests.st) [2ms]
    PASS [2/3] TEST_PROGRAM::ClassicReactorAlarmsHoldUntilReset (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::ClassicReactorChecksThePolymerSample (src/Tests.st) [1ms]
    3 passed, 0 failed, 0 errors (5704ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `BatchReactorClassic` numbers its steps from the
   recipe, 110 to 160 for recipe 1, and times the hold while the product is within 2 K of the
   recipe's temperature:

    ```st
    Hold(IN := (State = INT#100) AND (Phase = INT#30) AND (ProductTemp >= Target - REAL#2.0), PT := HoldTime);
    ```

    It heats at full steam to 1 K below the temperature, then holds it with OSCAT's PI controller,
    10 % of steam for each kelvin and an integral gain of 1 % per kelvin and second. The controller
    starts afresh at each hold:

    ```st
    Heating(ACT := ProductTemp, SET_POINT := Target, KP := REAL#10.0, KI := REAL#1.0, LL := REAL#0.0, LH := REAL#100.0, RST := NOT Holding);
    ```

    A press of start is the rising edge that the standard function block `R_TRIG` detects.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/multi_product_batch_reactor/oop
    ```

    ```text
    Running 4 ST test(s) in examples/OSCAT/multi_product_batch_reactor/oop
    PASS [1/4] TEST_PROGRAM::ReactorRunsAnAcidBatch (src/Tests.st) [3ms]
    PASS [2/4] TEST_PROGRAM::ReactorAlarmsHoldUntilReset (src/Tests.st) [0ms]
    PASS [3/4] TEST_PROGRAM::ReactorChecksThePolymerSample (src/Tests.st) [2ms]
    PASS [4/4] TEST_PROGRAM::FactoryBuildsEachRecipeAtItsFirstStep (src/Tests.st) [0ms]
    4 passed, 0 failed, 0 errors (9529ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `RecipeSequencer` implements `IBatchSequencer`, and its
   `ExecuteStep` holds the steps; `AcidSequencer`, `PolymerSequencer` and `BaseWashSequencer` extend
   it and override only what differs. The acid recipe's own check:

    ```st
    METHOD PUBLIC OVERRIDE ReadyToHeat : BOOL
    VAR_INPUT
        PH : REAL;
    END_VAR
    ReadyToHeat := PH < REAL#6.8;
    END_METHOD
    ```

    `SequencerFactory.Build` hands out a recipe's procedure at its first step. `BatchReactor` starts
    it, runs it in every scan of the batch, and works the valves and the agitator from its steps,
    holding the temperature with the OSCAT OOP library's `PiController`, which wraps `CTRL_PI`.
    `Main` sets the reactor up in its first scan.

5. Read `ReactorRunsAnAcidBatch` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}`, the task's cycle, and `TEST_FINISHED()`, it runs for 600
   cycles, 60 s of simulated time. It plays the reactor: the product warms by 0.02 K/s for each percent
   of steam, cools by 0.03 K/s for each percent of cooling, and loses 1 % a second of its excess over
   the 20 °C room. The temperatures and holds are illustrative, and the times far shorter than a real
   batch's.

## What happened

**An acid batch.** Start is pressed in cycle 5, and the batch waits in step 110 until the pH falls
below 6.8 in cycle 20. It heats at full steam, step 120, until 54 °C in cycle 207, and holds 55 °C
for 20 s, step 130, until cycle 408. It holds on in step 140 until the sample is released in cycle
500. It cools at full cooling, step 150, until 40 °C in cycle 546, when the batch is complete. Start
off in cycle 600 returns it to idle. The agitator runs at 60 % through the batch.

**The polymer sample.** A polymer batch at 72 °C is not complete at its first step, 210. It holds for
30 s, from cycle 4 to cycle 304, and waits in step 240. The sample released in cycle 310 at pH 6.2
does not let it go on; at pH 6.8 in cycle 320 it cools. The first Try-it releases the sample
without the polymer's own check.

**Alarms that hold.** A start pressed with a lid open is alarm 16#A002; the reset in cycle 5 returns
to idle, and the start still held starts nothing. A lost emergency stop in cycle 20 is alarm
16#A001: steam and agitator stop, and the cooling opens fully. A reset with the stop still lost
changes nothing; the one in cycle 30 returns to idle. A new press in cycle 36 starts the batch again
from its first step, 310, and 96 °C in cycle 40 is alarm 16#A003. The second Try-it hands the
recipe out where its last batch stopped.

```mermaid
stateDiagram-v2
    [*] --> Charge: start pressed
    Charge --> Heat: the recipe is ready to heat
    Heat --> Hold: 1 K below the recipe's temperature
    Hold --> Sample: the hold time within 2 K
    Sample --> Cool: the sample released and accepted
    Cool --> Complete: 40 °C or below
    Complete --> [*]: start off
```

An alarm in any step stops the batch until a reset.

## Try it yourself

- Release the polymer sample without its own check in the classic block: in `non-oop/src/Main.st`,
  change `SampleOk AND ((ActiveRecipe <> INT#2) OR (PH >= REAL#6.5))` to `SampleOk` and run the
  classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/multi_product_batch_reactor/non-oop
    ```

    ```text
    FAIL [3/3] TEST_PROGRAM::ClassicReactorChecksThePolymerSample src/Tests.st:141 [1ms]
        reason   : ASSERT_EQUAL failed: expected 240, actual 250 (cycle 319, t = T#31800ms)
    2 passed, 1 failed, 0 errors (5929ms)
    ```

    The batch cools a polymer whose pH the laboratory found too low. Change it back afterwards.
- Hand out a recipe where its last batch stopped, as this example's factory did: in
  `oop/src/Main.st`, change `BaseWash.Reset();` to `BaseWash.ClearError();` and run the OOP tests
  again:

    ```bash
    trust-dev test --project examples/OSCAT/multi_product_batch_reactor/oop
    ```

    ```text
    FAIL [2/4] TEST_PROGRAM::ReactorAlarmsHoldUntilReset src/Tests.st:112 [0ms]
        reason   : ASSERT_EQUAL failed: expected 310, actual 320 (cycle 36, t = T#3500ms)
    3 passed, 1 failed, 0 errors (9337ms)
    ```

    The new batch skips its charge and heats at once. Change it back afterwards.
- Add a fourth recipe, a rinse at 30 °C held for 5 s with the agitator at 50 %: a function block
  that extends `RecipeSequencer`, and one more case in `SequencerFactory.Build`.

## Reference

- Patterns used: [template method](../../../docs/guides/oop-concepts-in-st.md#template-method) and
  [factory](../../../docs/guides/oop-concepts-in-st.md#factory), with
  [inheritance](../../../docs/guides/oop-concepts-in-st.md#inheritance) and
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out:
  - dosing and weighing the charge;
  - temperature ramps instead of full steam, and a pressure controller;
  - a time limit on each step;
  - the batch record that a regulated plant keeps.
- When not to use this: a plant whose batches a batch management system runs to ISA-88, where the
  PLC only carries out the phases it is given.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the record, the interface, the template, the recipes, the factory, the reactor and `Main`, and
  `oop/src/Tests.st`, the OOP project. Both programs read the temperature in tenths of a degree and
  the pH in hundredths, and write the valves and the agitator in percent. Both `io.toml` files
  declare a Modbus TCP device at `127.0.0.1:1502` (unit 1) and an MQTT broker at `127.0.0.1:1883`,
  and their safe state closes the steam, opens the cooling fully and stops the agitator; the OOP
  project's `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Reactor.StartCommand` | `%IX0.0` | IN |
| `Reactor.AbortCommand` | `%IX0.1` | IN |
| `Reactor.LidClosedA` | `%IX0.2` | IN |
| `Reactor.LidClosedB` | `%IX0.3` | IN |
| `Reactor.EStopHealthy` | `%IX0.4` | IN |
| `Reactor.PressureReliefIntact` | `%IX0.5` | IN |
| `Reactor.SampleOk` | `%IX0.6` | IN |
| `Reactor.AlarmReset` | `%IX0.7` | IN |
| `Reactor.RecipeIdRaw` | `%IW2` | IN |
| `Reactor.ProductTempRaw` | `%IW4` | IN |
| `Reactor.PhRaw` | `%IW6` | IN |
| `Reactor.SteamValveRaw` | `%QW2` | OUT |
| `Reactor.CoolingValveRaw` | `%QW4` | OUT |
| `Reactor.AgitatorSpeedRaw` | `%QW6` | OUT |
| `Reactor.BatchCompleteOut` | `%QX0.0` | OUT |
| `Reactor.AlarmOut` | `%QX0.1` | OUT |
