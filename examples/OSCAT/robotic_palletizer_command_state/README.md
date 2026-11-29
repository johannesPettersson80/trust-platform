# Robotic Palletizer: A Handshake with the Robot

A palletizing cell has a robot pick each box from the infeed and place it on a pallet, and a pallet
conveyor exchanges the full pallet for an empty one. Run the classic version, one function block
with a state number, and the OOP version, a command per job and an object per state. Then watch
tests in simulated time play the robot, the infeed and the pallet conveyor through a full pallet, a
missed pick and a robot fault. You learn how a PLC hands a job to a robot and waits for it, why a new
job waits until the robot has dropped the done of the last one, and how commands and states share
the work.

## What you learn

- The PLC gives the robot a job number and a start; the robot reports done; the start drops. A new
  job starts only once the robot has dropped its done again, or the done of the last job would
  finish the new one at once. This example had no handshake: each job was done in the scan it
  started, and its program turned the robot on in every scan of a pick or a place.
- Four boxes make a pallet; then the pallet conveyor runs until the full pallet has left and an empty
  one is ready. This example counted every box as a pallet and exchanged the pallet after each.
- A pick that ends without vacuum on the gripper has the pusher reject the box instead, and a robot
  fault holds until a reset with the robot healthy again. This example's fault state could never be
  left, and its program set the cell up again in every scan, so it never got past its first pick.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/robotic_palletizer_command_state/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/robotic_palletizer_command_state/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicPalletizerFillsAPalletByHandshake (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicPalletizerRejectsAndHoldsAFault (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (5566ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicPalletizer` keeps its state in `StateId`:
   wait for a box 0, pick 10, place 20, exchange the pallet 30, reject the box 40, fault 90. In a pick
   or a place it starts the robot's job once the robot has dropped its done, and the job is done when
   the robot reports done again:

    ```st
    RobotStart := ((StateId = INT#10) OR (StateId = INT#20)) AND Started AND NOT JobDone;
    ```

    `RobotJob` tells the robot which job, 1 for a pick and 2 for a place.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/robotic_palletizer_command_state/oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/robotic_palletizer_command_state/oop
    PASS [1/3] TEST_PROGRAM::PalletizerFillsAPalletByHandshake (src/Tests.st) [0ms]
    PASS [2/3] TEST_PROGRAM::PalletizerRejectsAndHoldsAFault (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::RobotHandshakeWaitsForTheRobotToDropDone (src/Tests.st) [0ms]
    3 passed, 0 failed, 0 errors (9069ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `PickCommand` and `PlaceCommand` each drive the robot
   through a `RobotHandshake`:

    ```st
    IF NOT Run THEN
        Started := FALSE;
        Done := FALSE;
    ELSIF NOT Started THEN
        Started := NOT RobotDone;
    ELSIF RobotDone THEN
        Done := TRUE;
    END_IF;
    Start := Started AND NOT Done;
    ```

    `IndexPalletCommand` runs the pallet conveyor and `RejectBoxCommand` the pusher; all four
    implement `IRobotCommand`. Each state implements `IPalletizerState` and names the next state from
    its command's result. `PalletizerController` runs the command of its state, counts the boxes and
    pallets, and resets a state's command when it enters it. `Main` sets the cell up in its first scan.

5. Read `PalletizerFillsAPalletByHandshake` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#20ms'}`, the task's cycle, and `TEST_FINISHED()`, it runs for 117
   cycles, 2.34 s of simulated time. It plays the cell:
   - the robot reports done 10 scans after it sees the start, and drops done 2 scans after it sees
     the start drop;
   - a picked box leaves the infeed, and the next comes 15 scans later;
   - the full pallet leaves 5 scans into the exchange, and an empty one is ready 10 scans after that.

## What happened

**A full pallet.** The first pick starts in cycle 2 and is done in cycle 12. The place waits through
cycle 13, while the robot still reports the pick done, and starts in cycle 14, when the robot has
dropped it. The place is done in cycle 24, with one box on the pallet. The fourth box is placed in
cycle 102, when the pallet exchange starts, and the empty pallet is ready in cycle 117: one pallet
complete. The first Try-it finishes each job without waiting for the robot, and the cell runs ahead
of it.

**A missed pick and a fault.** In the second test the first pick ends without vacuum in cycle 12: the
pusher rejects the box, which has gone in cycle 15. The next box is picked, and its place starts in
cycle 43. The robot faults in cycle 50, which stops the job. A reset in cycle 55, with the robot
still faulted, changes nothing; the one in cycle 65, with the robot healthy again, returns to
waiting.

```mermaid
sequenceDiagram
    participant PLC as PLC (place command)
    participant R as Robot
    PLC->>R: job 2, start, once the robot has dropped done
    R-->>PLC: done
    PLC->>R: start off
    R-->>PLC: done off
    Note over PLC,R: only now may the next job start
```

## Try it yourself

- Finish each job without waiting for the robot, as this example did: in `non-oop/src/Main.st`,
  change `ELSIF RobotDone THEN` to `ELSIF TRUE THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/robotic_palletizer_command_state/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicPalletizerFillsAPalletByHandshake src/Tests.st:89 [0ms]
        reason   : ASSERT_EQUAL failed: expected 20, actual 0 (cycle 12, t = T#220ms)
    FAIL [2/2] TEST_PROGRAM::ClassicPalletizerRejectsAndHoldsAFault src/Tests.st:195 [0ms]
        reason   : ASSERT_EQUAL failed: expected 40, actual 10 (cycle 12, t = T#220ms)
    0 passed, 2 failed, 0 errors (5434ms)
    ```

    Each job is done a scan after its start, long before the robot has moved, and the box the robot
    never held reads as a missed pick. Change it back afterwards.
- Count every box as a pallet, as this example did: in `oop/src/Main.st`, change
  `BoxesPerPallet : INT := 4;` to `BoxesPerPallet : INT := 1;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/robotic_palletizer_command_state/oop
    ```

    ```text
    FAIL [1/3] TEST_PROGRAM::PalletizerFillsAPalletByHandshake src/Tests.st:102 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0, actual 30 (cycle 24, t = T#460ms)
    2 passed, 1 failed, 0 errors (9185ms)
    ```

    The pallet goes after its first box. Change it back afterwards.
- Add a time limit to the robot's jobs: a job that is not done within 1 s is a fault. Work out in
  which cycle the first test's first pick would trip with a limit of 0.1 s.

## Reference

- Patterns used: [command](../../../docs/guides/oop-concepts-in-st.md#command) and
  [state](../../../docs/guides/oop-concepts-in-st.md#state), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out:
  - the pallet's pattern, the place each box takes on a layer;
  - a time limit on the robot's jobs;
  - getting a box off the gripper when the robot faults while holding it;
  - the robot's own safety, which its controller and the cell's safety circuit carry.
- When not to use this: a cell whose robot runs the whole pattern on its own, where the PLC only
  reports boxes and pallets ready.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the cell's inputs, the handshake, the commands, the states, the controller and `Main`, and
  `oop/src/Tests.st`, the OOP project. The OOP project's `io.toml` declares a simulated EtherCAT
  master and an MQTT broker at `127.0.0.1:1883`, and its safe state drops the robot's start and job,
  the pusher and the pallet exchange; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Cell.BoxPresent` | `%IX0.0` | IN |
| `Cell.PalletReady` | `%IX0.1` | IN |
| `Cell.RobotHealthy` | `%IX0.2` | IN |
| `Cell.PickVacuumOk` | `%IX0.3` | IN |
| `Cell.RobotDone` | `%IX0.4` | IN |
| `Cell.FaultReset` | `%IX0.5` | IN |
| `Cell.RobotMoveOut` | `%QX0.0` | OUT |
| `Cell.RejectOut` | `%QX0.1` | OUT |
| `Cell.PalletIndexOut` | `%QX0.2` | OUT |
| `Cell.RobotJobOut` | `%QW2` | OUT |
