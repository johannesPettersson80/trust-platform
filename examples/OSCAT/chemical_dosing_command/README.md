# Chemical Dosing: Command and Memento

A water-treatment skid doses chlorine, alum and anti-scalant, each with its own amount and the same
safety checks: a valid analyser calibration, a pH between 4 and 9, and enough chemical in the tank.
Run the classic version and the OOP version of the dosing scheduler and read how the OOP version
makes each dose an object behind one interface and records the state before each dose. You learn
the Command and Memento patterns in Structured Text, why a refused dose leaves the queue, and what
happens when a program calls a method through an interface that holds no object.

## What you learn

- Command: each dose is a function block of its own behind `IDosingCommand`, which knows its
  amount, its id and its check (`CanExecute`); the scheduler queues one and executes it without
  knowing which chemical it is.
- Memento: before a dose runs, the command captures a `DosingMemento`, the pH, the tank level, the
  amount and the command's id, and the scheduler keeps the last one for an audit or an
  investigation.
- A refused dose is final: it leaves the queue and the operator issues it again, so it never runs
  later, after the conditions that refused it have changed unnoticed.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/chemical_dosing_command/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/chemical_dosing_command/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicDosingBranchesOnCommandType (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicDosingRejectionIsFinalAndCountedOnce (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5782ms)
    ```

2. Read the classic scheduler, `ClassicDosingScheduler` in `non-oop/src/Main.st`. `Enqueue` takes a
   command type into its one slot, and `ExecuteNext` picks the amount and the id with a `CASE` (1
   chlorine, 120 ml, 16#C001; 2 alum, 250 ml, 16#C002; any other anti-scalant, 80 ml, 16#C003),
   checks the calibration, the pH and the tank, and executes or refuses:

    ```st
    IF CalibrationValid AND SafePH AND (TankLevelMl >= RequiredVolume) THEN
        LastBeforePHValue := CurrentPH;
        LastCommandIdValue := CommandId;
        ExecutedCountValue := ExecutedCountValue + INT#1;
        ExecuteNext := TRUE;
    ELSE
        RejectedCountValue := RejectedCountValue + INT#1;
        ExecuteNext := FALSE;
    END_IF;
    HasPending := FALSE;
    ```

    With nothing queued it returns FALSE at once and counts no rejection.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/chemical_dosing_command/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/chemical_dosing_command/oop
    PASS [1/8] TEST_PROGRAM::DosingSchedulerEnqueuesCommandObject (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::DosingSchedulerExecutesQueuedCommandWithMemento (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::DosingSchedulerRejectsBadCalibrationBeforeExecute (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::DosingSchedulerAccumulatesAuditCountsAcrossCommandTypes (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::DosingCommandIdsAreVendorDistinct (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::ChlorineCommandCanExecutePermissiveCheck (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::DosingSchedulerEmptyQueueExecuteNextReturnsFalse (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::DosingSchedulerMementoRecordsBeforePh (src/Tests.st) [0ms]
    8 passed, 0 failed, 0 errors (7348ms)
    ```

4. Read the keystone, `DosingScheduler.ExecuteNext` in `oop/src/Main.st`. It asks the queued
   command whether it may run, captures the memento before the dose, and executes:

    ```st
    LastCanExecuteValue := Pending.CanExecute(CalibrationValid := CalibrationValid, TankLevelMl := TankLevelMl, SafePH := SafePH);
    IF LastCanExecuteValue THEN
        LastMemento := Pending.CaptureMemento(BeforePH := CurrentPH, TankLevelMl := TankLevelMl);
        LastExecuteResultValue := Pending.Execute();
    ```

    `Pending` is an `IDosingCommand` that holds a `ChlorineDoseCommand`, an `AlumDoseCommand` or an
    `AntiScalantDoseCommand`. Before these lines a guard returns FALSE when nothing is queued, as
    `Pending` then holds no object.

5. Read `Main` at the end of `oop/src/Main.st`. It sets the scheduler up once, queues a chlorine
   dose on a new press of `EnqueueChlorine`, executes on a new press of `ExecuteCommand`, and gives
   `PumpStartOut` for that one scan when the dose was accepted; `RejectOut` shows a refused dose
   until the next execute.

## What happened

**Each dose an object.** The classic `CASE` holds every chemical's amount and id in the
scheduler, and a fourth chemical is another branch of it. In the OOP version each chemical is a
function block that implements `IDosingCommand`: a caustic dose for pH correction would be a new
function block with its own check, and the scheduler stays as it is. Both versions use the same
amounts and ids.

**The state before the dose.** `CaptureMemento` records the pH, the tank level, the amount and the
id before `Execute`, so the record shows the conditions the dose was given in. The scheduler keeps
the last memento (`LastBeforePH` reads its pH) and pushes each executed id onto `AuditLog`, a queue
of 32 ids that nothing in the example reads back: once it is full it refuses further ids.

**A refused dose leaves the queue.** A dose refused for a bad calibration, a pH outside 4 to 9 or
a low tank counts one rejection and is dropped; the operator issues it again. Kept in the queue, it
would run at the next execute, after the conditions that refused it may have changed unnoticed.

**One dose per press.** `Main` reacts to the rising edges of its two commands, so a held button
queues and doses once, not in every 100 ms scan, and the pump start is a pulse: the metering
pump's own controller doses the amount. The classic program doses chlorine once, in its first
scan.

```mermaid
sequenceDiagram
    participant Main
    participant S as DosingScheduler
    participant C as Pending (IDosingCommand)
    Main->>S: Enqueue(Chlorine), on a new press
    Main->>S: ExecuteNext(calibration, tank, pH), on a new press
    S->>C: CanExecute(calibration, tank, pH within 4 to 9)
    alt allowed
        S->>C: CaptureMemento(pH, tank)
        S->>C: Execute()
        S-->>Main: TRUE, the pump start for one scan
    else refused
        S-->>Main: FALSE, the command leaves the queue
    end
```

## Try it yourself

- Keep a refused dose in the queue: in `non-oop/src/Main.st`, change `HasPending := FALSE;` to
  `HasPending := NOT ExecuteNext;` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/chemical_dosing_command/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ClassicDosingRejectionIsFinalAndCountedOnce src/Tests.st:23 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE
    1 passed, 1 failed, 0 errors (5801ms)
    ```

    The chlorine dose refused for the bad calibration ran at the next execute. Change it back
    afterwards.
- Take the empty-queue guard out: in `oop/src/Main.st`, change `IF NOT HasPending THEN` to
  `IF FALSE THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/chemical_dosing_command/oop
    ```

    ```text
    ERROR [7/8] TEST_PROGRAM::DosingSchedulerEmptyQueueExecuteNextReturnsFalse src/Main.st:264 [0ms]
        reason   : null reference dereference
    7 passed, 0 failed, 1 errors (7454ms)
    ```

    With nothing queued, `Pending` holds no object, and the call through it stops the test with a
    runtime error instead of an assertion: `ERROR`, not `FAIL`. Change it back afterwards.
- Add a caustic dose for pH correction: a function block that implements `IDosingCommand` with its
  own amount, id and check, and a test that the scheduler executes it.

## Reference

- Patterns used: [Command](../../../docs/guides/oop-concepts-in-st.md#command) and
  [Memento](../../../docs/guides/oop-concepts-in-st.md#memento), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [IMPLEMENTS](../../../docs/guides/oop-concepts-in-st.md#implements),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition); the memento is a
  `STRUCT`, `DosingMemento`.
- What the example leaves out:
    - the pH after the dose: the memento captures the state before it only;
    - a real pump: `Execute` sets a flag, and `Main` gives the pump start;
    - undo: each command has an `Undo` that clears its flag, but nothing calls it, and a dose cannot
      be taken back;
    - a queue of several commands: `Pending` is one slot, so `Enqueue` refuses a second command
      until the first has run or been refused;
    - replay: `ReplayLast` returns the last executed id and runs nothing; the airport example,
      `../airport_baggage_command_observer`, explains what a replay needs.
- When not to use this: one chemical without an audit, a dosing recipe that a batch sequencer
  already owns, or doses that the scan gives unconditionally.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the memento, the interface, the three commands, the scheduler and `Main`, and `oop/src/Tests.st`,
  the OOP project. The OOP project's `io.toml` declares the analysers as a Modbus RTU slave (51) on
  a loopback device, `loop://water-treatment-analyzers`, and an MQTT broker at `127.0.0.1:1883`, and
  switches the pump start off in its safe state; its `runtime.toml` exposes
  `Dosing.ExecutedCount`, `Dosing.RejectedCount`, `Dosing.LastCommandId` and `Dosing.LastBeforePH`
  over OPC UA.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Dosing.EnqueueChlorine` | `%IX0.0` | IN |
| `Dosing.ExecuteCommand` | `%IX0.1` | IN |
| `Dosing.CalibrationValid` | `%IX0.2` | IN |
| `Dosing.PHRaw` | `%IW2` | IN |
| `Dosing.TankLevelRaw` | `%IW4` | IN |
| `Dosing.PumpStartOut` | `%QX0.0` | OUT |
| `Dosing.RejectOut` | `%QX0.1` | OUT |
