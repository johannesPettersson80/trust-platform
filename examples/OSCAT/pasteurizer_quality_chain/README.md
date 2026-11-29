# Pasteurizer: Forward Only What the Tube Has Held Hot Enough

An HTST pasteurizer heats milk or cream, holds it in a holding tube, and a flow diversion valve
sends it forward only if it was held hot enough for long enough; otherwise it goes back to the
balance tank. Run the classic version, one function block with a timer, and the OOP version, a
template for the diversion with a recipe per product and a chain that escalates each divert, and
watch tests in simulated time forward, divert and escalate. You learn why more flow is the danger
in a holding tube, why the valve waits a whole hold time before it forwards again, and how a chain
decides who handles a divert. The temperatures and holds are illustrative; a real pasteurizer
follows the rules that apply to its product and its country.

## What you learn

- The holding tube holds 50 l, so the product spends 50 l divided by the flow in it: more flow means
  less time. At most 200 l/min holds milk the 15 s it needs. This example's check was the wrong way
  round: it forwarded only at 100 l/min or more.
- The valve forwards only when the temperature at the tube's end has been at least the recipe's,
  and the flow at most its limit, for the whole hold time, so that every litre in the tube was held;
  it diverts at once when either fails.
- Each new divert goes once through an escalation chain: the heating recovers by itself, an operator
  acknowledges, a supervisor decides, or the batch is aborted.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/pasteurizer_quality_chain/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/pasteurizer_quality_chain/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicPasteurizerHoldsBeforeItForwards (src/Tests.st) [1ms]
    PASS [2/2] TEST_PROGRAM::ClassicPasteurizerDivertsTooMuchFlow (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6150ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicPasteurizer` takes the recipe's
   temperature, hold and flow limit, milk 72.0 °C for 15 s at most 200 l/min, cream 75.0 °C for 20 s
   at most 150 l/min, and lets a timer decide:

    ```st
    InSpec(IN := ProductTemp >= RequiredTemperature AND FlowLpm <= MaxFlowLpm, PT := HoldTime);
    Forward := InSpec.Q;
    Divert := NOT Forward;
    Alarm := Divert AND FlowLpm > REAL#0.0;
    ```

    The timer's output comes only after its input has been true for the whole hold; a false input
    drops it at once.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/pasteurizer_quality_chain/oop
    ```

    ```text
    Running 5 ST test(s) in examples/OSCAT/pasteurizer_quality_chain/oop
    PASS [1/5] TEST_PROGRAM::PasteurizerHoldsBeforeItForwards (src/Tests.st) [2ms]
    PASS [2/5] TEST_PROGRAM::PasteurizerDivertsTooMuchFlow (src/Tests.st) [1ms]
    PASS [3/5] TEST_PROGRAM::PasteurizerEscalatesEachDivertOnce (src/Tests.st) [3ms]
    PASS [4/5] TEST_PROGRAM::QualityAlarmHandlersTakeTheirDivertsAndPassTheRest (src/Tests.st) [0ms]
    PASS [5/5] TEST_PROGRAM::PasteurizerRecipesGiveTheirNumbers (src/Tests.st) [0ms]
    5 passed, 0 failed, 0 errors (7331ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `BasePasteurizerTemplate.RunTemplate` holds the
   diversion: its `Heat` and `Hold` steps check the temperature and the flow, and its timer the hold.
   `MilkPasteurizer` and `CreamPasteurizer` give only their temperature and hold seconds; the flow
   limit follows:

    ```st
    METHOD PUBLIC MaxFlowLpm : REAL
    MaxFlowLpm := REAL#3000.0 / INT_TO_REAL(RequiredHoldSeconds());
    END_METHOD
    ```

    `PasteurizerController` runs both products' templates in every scan and lets the recipe choose,
    and sends each new divert once through the chain of `LocalRecoveryHandler`,
    `OperatorAcknowledgeHandler`, `SupervisorEscalateHandler` and `BatchAbortHandler`. `Main` builds the
    chain in its first scan.

5. Read `PasteurizerHoldsBeforeItForwards` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs for 460 cycles, 46 s of
   simulated time: milk at 72.5 °C and 200 l/min, with a dip to 71.8 °C from cycle 300 to cycle 309.

## What happened

**Held, then forward.** The temperature and the flow are in spec from cycle 1, and the product goes
forward 15 s later, in cycle 151; in cycle 150 the valve still diverts. The dip to 71.8 °C in cycle
300 diverts in that scan. Back at 72.5 °C from cycle 310, the product goes forward again only after
another 15 s, in cycle 460: the product that passed the dip must leave the tube first. The second
Try-it forwards as soon as the temperature and flow are in spec, and the valve is open in cycle 150.

**More flow, less hold.** Milk hot enough but at 220 l/min spends only 50 l / 220 l/min = 13.6 s in
the tube: the valve never forwards. Cream at 75.5 °C and its limit of 150 l/min goes forward after its
20 s, in cycle 201. The first Try-it puts back this example's check, and the milk at 220 l/min goes
forward. This example also took the hold as an input word, and its program fixed it at 15 s, so
cream, which needs 20, never went forward.

**Escalation, once per divert.** Milk goes forward in cycle 151. A dip to 71.5 °C in cycle 200, less
than 1 K short, is a new divert that local recovery takes (1). A dip to 70.0 °C in cycle 400 is too
deep, and the operator acknowledges it (2). A dip to 70.0 °C in cycle 600, with no operator and no
supervisor, aborts the batch (4). This example ran its chain in every scan of a divert.

```mermaid
stateDiagram-v2
    [*] --> Divert
    Divert --> Forward: temperature and flow in spec for the whole hold
    Forward --> Divert: temperature short, or flow over its limit, at once
```

## Try it yourself

- Put back this example's flow check in the classic block: in `non-oop/src/Main.st`, change
  `FlowLpm <= MaxFlowLpm` to `FlowLpm >= REAL#100.0` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/pasteurizer_quality_chain/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ClassicPasteurizerDivertsTooMuchFlow src/Tests.st:51 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 200, t = T#19900ms)
    1 passed, 1 failed, 0 errors (6176ms)
    ```

    Milk held only 13.6 s goes forward. Change it back afterwards.
- Forward without waiting for the hold in the OOP template: in `oop/src/Main.st`, change
  `LastResult.Forward := InSpec.Q;` to `LastResult.Forward := InSpec.IN;` and run the OOP tests
  again:

    ```bash
    trust-dev test --project examples/OSCAT/pasteurizer_quality_chain/oop
    ```

    ```text
    FAIL [1/5] TEST_PROGRAM::PasteurizerHoldsBeforeItForwards src/Tests.st:28 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 150, t = T#14900ms)
    4 passed, 1 failed, 0 errors (7527ms)
    ```

    The valve forwards product that the tube has not yet held long enough. Change it back
    afterwards.
- Work out the flow limit for a product that needs 25 s, and in which cycle it would go forward at
  its limit.

## Reference

- Patterns used: [template method](../../../docs/guides/oop-concepts-in-st.md#template-method) and
  [chain of responsibility](../../../docs/guides/oop-concepts-in-st.md#chain-of-responsibility),
  with [inheritance](../../../docs/guides/oop-concepts-in-st.md#inheritance) and
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: the heating and cooling sections, a temperature recorder, the
  regulatory checks of the diversion valve, and the cleaning of the line after a divert.
- When not to use this: a pasteurizer whose diversion its supplier's certified controller runs, as
  the rules for public milk supply usually require.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the records, the interface, the template, the recipes, the handlers, the controller and `Main`,
  and `oop/src/Tests.st`, the OOP project. The OOP project reads the temperature in tenths of a
  degree and the flow in litres a minute. Its `io.toml` declares a Modbus RTU flowmeter (slave 31 on
  `loop://pasteurizer-flowmeter`) and an MQTT broker at `127.0.0.1:1883`, and its safe state closes
  the forward valve and opens the divert valve; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Pasteurizer.RecipeId` | `%IW2` | IN |
| `Pasteurizer.ProductTempRaw` | `%IW4` | IN |
| `Pasteurizer.FlowRateRaw` | `%IW6` | IN |
| `Pasteurizer.OperatorAck` | `%IX0.0` | IN |
| `Pasteurizer.SupervisorOnline` | `%IX0.1` | IN |
| `Pasteurizer.ForwardValveOut` | `%QX0.0` | OUT |
| `Pasteurizer.DivertValveOut` | `%QX0.1` | OUT |
| `Pasteurizer.AlarmOut` | `%QX0.2` | OUT |
