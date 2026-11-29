# Tunnel Washer: A Chain That Decides Each Batch Once

A tunnel washer for laundry measures each finished batch, its soil level, the detergent's
conductivity and the rinse water's, and decides what happens to it: release, wash again with a
detergent dose, rinse longer, hold for an operator or reject. Run the classic version, one
function block, and the OOP version, a chain of responsibility in which each handler takes the
batches it is for and passes the others on, and watch a test in simulated time put five batches
through. You learn how the order of a chain decides, why the chain needs a handler that releases a
clean batch, and why a batch is decided once, on its finishing edge, not in every scan.

## What you learn

- A chain of handlers takes each batch at the first handler that is for it: release a clean
  batch, dose heavy soil with weak detergent, rinse a dirty rinse longer, hold the rest for an
  operator, and reject it if there is none.
- The chain starts with the release: this example had no release, so a clean batch went to the
  operator, and was rejected when nobody was there.
- A batch is decided once, on the rising edge of its done signal, and the decision holds until the
  next batch: this example decided in every scan and counted a reject in every one.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/tunnel_washer_chain/non-oop
    ```

    ```text
    Running 1 ST test(s) in examples/OSCAT/tunnel_washer_chain/non-oop
    PASS [1/1] TEST_PROGRAM::ClassicWasherDecidesEachBatchOnce (src/Tests.st) [0ms]
    1 passed, 0 failed, 0 errors (6147ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicWasherQuality` decides only on the
   batch's finishing edge, in the chain's order:

    ```st
    BatchEdge(CLK := BatchDone);
    IF BatchEdge.Q THEN
        IF SoilLevel <= REAL#70.0 AND RinseConductivity <= REAL#1.5 THEN
            Decision := INT#1;
            Released := Released + UDINT#1;
        ELSIF SoilLevel > REAL#70.0 AND Conductivity < REAL#3.0 THEN
    ```

    The decisions are numbered in that order, 1 release to 5 reject, and each has its counter.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/tunnel_washer_chain/oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/tunnel_washer_chain/oop
    PASS [1/2] TEST_PROGRAM::WasherDecidesEachBatchOnce (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::WasherHandlersTakeTheirBatchesAndPassTheRest (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (7775ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. Each handler implements `IWasherQualityHandler`: it
   answers with its own number or passes the batch to the next handler. `Initialize` links the
   chain and points `Chain` at its head:

    ```st
    Release.SetNext(NextHandler := AutoDose);
    AutoDose.SetNext(NextHandler := ExtendRinse);
    ExtendRinse.SetNext(NextHandler := OperatorHold);
    OperatorHold.SetNext(NextHandler := RejectBatch);
    Chain := Release;
    ```

    `Update` asks `Chain` on the batch's finishing edge, and an array of the OSCAT OOP library's
    `DwordCounter` counts each decision. `Main` builds the chain in its first scan and gives each
    decision its own output.

5. Read `WasherDecidesEachBatchOnce` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs for 100 cycles, 10 s of
   simulated time: a batch finishes every 2 s, holding its done signal for five scans.

## What happened

**Five batches, five decisions.** A clean batch (soil 40 %, detergent 4 mS/cm, rinse 0.5 mS/cm) in
cycle 10, with no operator there, is released. Heavy soil with weak detergent (80 %, 2 mS/cm) in
cycle 30 is dosed. A dirty rinse (2 mS/cm) in cycle 50 is rinsed longer. Heavy soil with strong
detergent (80 %, 4 mS/cm) in cycle 70 is held for the operator who has come, and the same in cycle
90, after the operator has left, is rejected. Each decision holds until the next batch, and each
counter reads 1, however long the done signal stays on.

**Deciding once.** The first Try-it decides in every scan while the done signal is on, and each
batch counts five times. This example used to decide in every scan, whether a batch had finished
or not; it also read a fixed rinse conductivity of 0.8 in place of a measurement.

**The order of the chain.** The second Try-it points `Chain` at the dose handler, which leaves the
release out of the chain: the clean batch in cycle 10 goes past every handler to the reject. That
was this example's chain, which had no release.

```mermaid
sequenceDiagram
    participant W as Washer (TunnelWasherQualityController)
    participant R as Release
    participant D as AutoDose
    participant X as ExtendRinse
    participant O as OperatorHold
    participant J as RejectBatch
    W->>R: Handle(batch) on the finishing edge
    R->>D: not clean: pass on
    D->>X: not heavy soil with weak detergent: pass on
    X->>O: rinse clean: pass on
    O->>J: no operator: pass on
    J-->>W: 5, reject
```

## Try it yourself

- Decide the classic batch in every scan: in `non-oop/src/Main.st`, change `IF BatchEdge.Q THEN` to
  `IF BatchDone THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/tunnel_washer_chain/non-oop
    ```

    ```text
    FAIL [1/1] TEST_PROGRAM::ClassicWasherDecidesEachBatchOnce src/Tests.st:44 [0ms]
        reason   : ASSERT_EQUAL failed: expected 1, actual 5 (cycle 100, t = T#9900ms)
    0 passed, 1 failed, 0 errors (6164ms)
    ```

    Each batch counts once per scan of its done signal. Change it back afterwards.
- Start the OOP chain at the dose handler: in `oop/src/Main.st`, change `Chain := Release;` to
  `Chain := AutoDose;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/tunnel_washer_chain/oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::WasherDecidesEachBatchOnce src/Tests.st:37 [0ms]
        reason   : ASSERT_EQUAL failed: expected 1, actual 5 (cycle 10, t = T#900ms)
    1 passed, 1 failed, 0 errors (7854ms)
    ```

    Without the release a clean batch is rejected. Change it back afterwards.
- Add a handler that sends a batch with a very high rinse conductivity, above 4 mS/cm, to the
  operator before the extended rinse, and work out which of the test's batches it changes.

## Reference

- Patterns used: [chain of responsibility](../../../docs/guides/oop-concepts-in-st.md#chain-of-responsibility),
  with [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: carrying out the decisions, the second wash, the longer rinse and
  the operator's release, and a limit on how often one batch may be washed again.
- When not to use this: a washer that releases every batch on a fixed programme, with no
  measurements to decide on.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the batch record, the interface, the handlers, the controller and `Main`, and `oop/src/Tests.st`,
  the OOP project. The OOP project's `io.toml` declares a Modbus RTU device (slave 131 on
  `loop://washer-conductivity`) and an MQTT broker at `127.0.0.1:1883`, and its safe state stops the
  dosing pump and drops the reject, release, rinse and hold commands; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Washer.SoilLevelRaw` | `%IW2` | IN |
| `Washer.ConductivityRaw` | `%IW4` | IN |
| `Washer.RinseConductivityRaw` | `%IW6` | IN |
| `Washer.OperatorAvailable` | `%IX0.0` | IN |
| `Washer.BatchDone` | `%IX0.1` | IN |
| `Washer.DosePumpOut` | `%QX0.0` | OUT |
| `Washer.RejectOut` | `%QX0.1` | OUT |
| `Washer.ReleaseOut` | `%QX0.2` | OUT |
| `Washer.RinseOut` | `%QX0.3` | OUT |
| `Washer.HoldOut` | `%QX0.4` | OUT |
