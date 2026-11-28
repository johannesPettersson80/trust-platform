# Crane Hoist Cell: Adapter and State

An overhead bridge crane runs an ABB hoist drive and a Siemens travel drive from one pendant, with
lift, travel and lower buttons, an upper limit switch and an overload sensor. Each drive reports
running and faulted in bits of its own and its fault codes in a namespace of its own. Run the
classic version, one function block with a `CASE` over the motions, and the OOP version, in which
adapters give both drives one interface and each motion is an object that decides its own exits,
and watch a test in simulated time count the hoist's operating time with OSCAT's `ONTIME`. You
learn how an adapter hides a vendor's encoding, how a state machine of objects moves, and why a
fault must hold until a deliberate reset. This example teaches the patterns; a real crane's
overload and limit protection belongs in safety-rated circuits, not only in a PLC program.

## What you learn

- Adapter: `AbbHoistAdapter` and `SiemensTravelAdapter` decode their vendor's status word and fault
  code behind one interface, `IHoistDrive`, so the controller asks both drives the same way.
- State: each motion, parked, lifting, travelling, lowering and fault, is a function block that
  returns the next state; the controller keeps the current one and swaps it when the number
  changes.
- A fault holds until a reset given with its cause gone and no motion held, so a reset alone never
  moves the crane; and a state machine that is set up again in every scan holds nothing at all.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/crane_hoist_adapter_state/non-oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/crane_hoist_adapter_state/non-oop
    PASS [1/3] TEST_PROGRAM::ClassicCraneDecodesFaultAndStateInline (src/Tests.st) [0ms]
    PASS [2/3] TEST_PROGRAM::ClassicCraneStopsAtTheUpperLimitAndResets (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::ClassicCraneCountsTheHoistsOperatingTime (src/Tests.st) [0ms]
    3 passed, 0 failed, 0 errors (5351ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. Its function block decodes the fault bit, bit 3,
   of both status words, then moves between state 0, parked, 10, lifting, 20, travelling, 30,
   lowering, and 90, a fault. Lifting ends like this:

    ```st
    10:
        IF Fault OR UpperLimit THEN
            StateId := 90;
        ELSIF NOT LiftCommand THEN
            IF TravelCommand THEN
                StateId := 20;
            ELSIF LowerCommand THEN
                StateId := 30;
            ELSE
                StateId := 0;
            END_IF;
        END_IF;
    ```

    The block switches `HoistUp`, `HoistDown`, `TravelRun` and `Alarm` from the state, and
    `ONTIME` counts the seconds the hoist lifts or lowers and how often it starts.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/crane_hoist_adapter_state/oop
    ```

    ```text
    Running 17 ST test(s) in examples/OSCAT/crane_hoist_adapter_state/oop
    PASS [1/17] TEST_PROGRAM::CraneUsesStateObjectsForMotion (src/Tests.st) [0ms]
    PASS [2/17] TEST_PROGRAM::CraneAdapterNormalizesDriveFault (src/Tests.st) [0ms]
    PASS [3/17] TEST_PROGRAM::CraneTransitionsThroughMultipleMotionStatesOnOneInstance (src/Tests.st) [0ms]
    PASS [4/17] TEST_PROGRAM::CraneLiftingStateExitsToEverySuccessor (src/Tests.st) [0ms]
    PASS [5/17] TEST_PROGRAM::CraneLiftingForwardsToLowering (src/Tests.st) [0ms]
    PASS [6/17] TEST_PROGRAM::CraneLiftingTrapsUpperLimit (src/Tests.st) [0ms]
    PASS [7/17] TEST_PROGRAM::CraneTravellingForwardsBackToLifting (src/Tests.st) [0ms]
    PASS [8/17] TEST_PROGRAM::CraneLoweringForwardsToTravelling (src/Tests.st) [0ms]
    PASS [9/17] TEST_PROGRAM::CraneOverloadFromAnyMotionForcesFault (src/Tests.st) [0ms]
    PASS [10/17] TEST_PROGRAM::CraneOverloadFromParkedFaults (src/Tests.st) [0ms]
    PASS [11/17] TEST_PROGRAM::CraneFaultHoldsUntilAReset (src/Tests.st) [0ms]
    PASS [12/17] TEST_PROGRAM::CraneAbbAdapterDecodesStatusWordIsolated (src/Tests.st) [0ms]
    PASS [13/17] TEST_PROGRAM::CraneSiemensAdapterDecodesStatusWordIsolated (src/Tests.st) [0ms]
    PASS [14/17] TEST_PROGRAM::CraneTravelFaultDrivesControllerFault (src/Tests.st) [0ms]
    PASS [15/17] TEST_PROGRAM::CraneAllCommandsAtOncePicksLift (src/Tests.st) [0ms]
    PASS [16/17] TEST_PROGRAM::CraneEmptyCommandsHoldParked (src/Tests.st) [0ms]
    PASS [17/17] TEST_PROGRAM::CraneCountsTheHoistsOperatingTime (src/Tests.st) [0ms]
    17 passed, 0 failed, 0 errors (8593ms)
    ```

4. Read the OOP program, `oop/src/Main.st`, from the top: the interface `IHoistDrive` and its two
   adapters, the interface `ICraneState` and its five states, then `CraneController`. The fault
   state decides the one way out of a fault:

    ```st
    IF ResetCommand AND NOT DriveFault AND NOT Overload AND NOT LiftCommand AND NOT TravelCommand AND NOT LowerCommand THEN
        OnExecute := INT#0;
    ELSE
        OnExecute := INT#90;
    END_IF;
    ```

    In every scan, `Main` passes both drives' status and fault words to `Crane.ReadDriveStatus`,
    runs `Crane.Update` with the pendant, the limit, the overload and the reset, and switches one
    output per motion. It calls `Crane.Initialize` only in its first scan.

5. Read `CraneCountsTheHoistsOperatingTime` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#50ms'}`, the crane task's cycle time, and `TEST_FINISHED()` it
   runs once per 50 ms cycle in simulated time: lift for 30 cycles, stop for 10, and lower from
   cycle 41.

## What happened

**One interface for two vendors.** The ABB drive reports running in bit 2 (`16#0004`) and the
Siemens drive in bit 10 (`16#0400`); both report a fault in bit 3 (`16#0008`). Each adapter puts its
vendor's namespace in front of the drive's fault code, `16#A0000000` for ABB and `16#50000000` for
Siemens, so an ABB fault `16#44` reads as `16#A0000044` and a Siemens fault `16#55` as
`16#50000055`, as `CraneAdapterNormalizesDriveFault` and `CraneTravelFaultDrivesControllerFault`
check.

**States as objects.** Each state's `OnExecute` returns the next state's number: lifting returns 90
on a drive fault, an overload or the upper limit, hands over to travelling or lowering in one scan
when lift is released and another motion is held, and parks otherwise. The controller swaps
`Current` when the number changes and runs one drive at a time, stopping the other also on a
direct hand-over. Lowering runs the hoist with a negative speed and switches `HoistDownOut`.

**A fault holds until a deliberate reset.** In `CraneFaultHoldsUntilAReset` the crane stays in
fault while the drive still reports its fault, while the drives are healthy but nobody resets,
and when the reset comes with lift held; only a reset with the cause gone and no motion held parks
it, and a new lift command lifts. The second Try-it drops the last condition, and the reset parks
the crane with lift held, ready to lift in the next scan. Reaching the upper limit is a fault too:
after a reset with the limit still made, lift is refused and lowering allowed, as
`ClassicCraneStopsAtTheUpperLimitAndResets` checks and the first Try-it breaks.

**Setup in the first scan.** The program used to call `Crane.Initialize` in every scan, which put
the crane back in parked each time: a fault vanished with its cause, and the states were in effect
only parked's table. `Main` now sets the crane up once.

**Counting the hoist's use.** `ONTIME` adds, in each cycle the hoist runs, the time since its call
before, and nothing in its first call. By cycle 30 it has 1.45 s, so 1 whole second; parked, it
adds nothing; lowering adds 50 ms a cycle from cycle 41, which completes the second second at
cycle 51. The hoist has started twice. A crane's design life is counted in hours of use, which is
why such a record is kept.

**Blocks or objects.** The classic block decodes the drives and runs every motion in one `CASE`: a
further vendor means more bit masks in the same block, and a further motion a branch and new exits
in the others. In the OOP project a vendor is one more adapter, and a motion one more state, its
number in `ResolveState` and its exits in the states that lead to it.

```mermaid
stateDiagram-v2
    [*] --> Parked
    Parked --> Lifting: lift, limit not made
    Parked --> Travelling: travel
    Parked --> Lowering: lower
    Lifting --> Parked: lift released
    Travelling --> Parked: travel released
    Lowering --> Parked: lower released
    Parked --> Fault: drive fault or overload
    Lifting --> Fault: drive fault, overload or upper limit
    Travelling --> Fault: drive fault or overload
    Lowering --> Fault: drive fault or overload
    Fault --> Parked: reset, cause gone, no motion held
```

The diagram leaves out the hand-overs from one motion to another in a single scan.

## Try it yourself

- Let the classic controller lift on through the upper limit: in `non-oop/src/Main.st`, change
  `IF Fault OR UpperLimit THEN` to `IF Fault THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/crane_hoist_adapter_state/non-oop
    ```

    ```text
    FAIL [2/3] TEST_PROGRAM::ClassicCraneStopsAtTheUpperLimitAndResets src/Tests.st:28 [0ms]
        reason   : ASSERT_EQUAL failed: expected 90, actual 10
    2 passed, 1 failed, 0 errors (5323ms)
    ```

    The hoist goes on lifting into the limit, as this controller did before. Change it back
    afterwards.
- Let a reset clear a fault with a motion held: in `oop/src/Main.st`, change
  `IF ResetCommand AND NOT DriveFault AND NOT Overload AND NOT LiftCommand AND NOT TravelCommand AND NOT LowerCommand THEN`
  to `IF ResetCommand AND NOT DriveFault AND NOT Overload THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/crane_hoist_adapter_state/oop
    ```

    ```text
    FAIL [11/17] TEST_PROGRAM::CraneFaultHoldsUntilAReset src/Tests.st:150 [0ms]
        reason   : ASSERT_EQUAL failed: expected 90, actual 0
    16 passed, 1 failed, 0 errors (8466ms)
    ```

    The reset parks the crane with lift held, and the next scan would lift. Change it back
    afterwards.
- Many cranes let the operator lower a load after an overload. Change the states so that an
  overload refuses lifting but allows lowering, without a fault, and work out the states for lift,
  an overload while lifting, lower, the overload gone, and lift, before you write the test.

## Reference

- Patterns used: [adapter](../../../docs/guides/oop-concepts-in-st.md#adapter) and
  [state](../../../docs/guides/oop-concepts-in-st.md#state), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface),
  [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out:
    - the safety functions themselves: a real crane's overload, limit and emergency stop act
      through safety-rated circuits, and a program like this one reports and follows them;
    - a speed reference and ramps: the controller passes 40 % to the hoist and 35 % to the travel
      drive, and the adapters keep only whether the drive runs;
    - a lower limit, end-of-travel limits and slack-rope detection;
    - a pause when the operator reverses the hoist from lifting straight to lowering;
    - a table that translates each vendor's fault codes into plant codes.
- When not to use this: one drive vendor and one or two motions, where the classic block is
  shorter; the patterns earn their cost on a refurbished crane that mixes vendors, or when a
  further motion is likely.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interfaces, the adapters, the states, the controller and `Main`, and `oop/src/Tests.st`, the
  OOP project. The OOP project's `io.toml` declares a Modbus RTU device (slave 111 on
  `loop://crane-hoist-drive`) and a simulated EtherCAT master, and switches the hoist and travel
  outputs off in its safe state; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Crane.LiftCommand` | `%IX0.0` | IN |
| `Crane.TravelCommand` | `%IX0.1` | IN |
| `Crane.LowerCommand` | `%IX0.2` | IN |
| `Crane.UpperLimit` | `%IX0.3` | IN |
| `Crane.Overload` | `%IX0.4` | IN |
| `Crane.ResetCommand` | `%IX0.5` | IN |
| `Crane.HoistStatusWord` | `%IW2` | IN |
| `Crane.HoistFaultWord` | `%IW4` | IN |
| `Crane.TravelStatusWord` | `%IW6` | IN |
| `Crane.TravelFaultWord` | `%IW8` | IN |
| `Crane.HoistUpOut` | `%QX0.0` | OUT |
| `Crane.TravelEnableOut` | `%QX0.1` | OUT |
| `Crane.AlarmOut` | `%QX0.2` | OUT |
| `Crane.HoistDownOut` | `%QX0.3` | OUT |
