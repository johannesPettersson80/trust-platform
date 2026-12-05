# Mixed-Vendor Drives: One Cell, Three Status Words

A conveyor cell runs three drives from three makers, ABB, Danfoss and Siemens, and each reports in
its own status word whether it runs and whether it has tripped. Run the classic version, one
function block that reads the three words, and the OOP version, in which an adapter per maker
turns its word into the same answers, and watch tests in simulated time play the drives with their
makers' real words. You learn which bits mean running and tripped in each maker's profile, why a
fault must be seen while the cell stands still, and how an adapter keeps the cell free of any
maker's bits.

## What you learn

- Each maker numbers the bits differently: the ABB Drives profile has running, RDY_REF, at bit 2 and
  TRIPPED at bit 3; the Danfoss FC profile has in operation at bit 11 and trip at bit 3; the Siemens
  PROFIdrive status word ZSW1 has operation enabled at bit 2 and fault present at bit 3. This
  example's comments called its bits "a normalized test profile": Danfoss bit 8 for running, which
  is speed = reference, bit 1 for a fault, which is drive ready, and Siemens bit 10 for running,
  which is a speed comparison.
- A tripped drive counts as a fault whether the cell runs or not, so it is seen before the next
  start; this example looked at faults only while the drives were told to run.
- The drives run while the run command is on, the pull cord is intact and no drive has tripped.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/mixed_vendor_vfd_adapter/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/mixed_vendor_vfd_adapter/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicCellReadsEachMakersStatusWord (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicCellSeesAFaultAtRest (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6219ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicMotorCell` masks each word with its
   maker's bits:

    ```st
    DanfossRunning := (DanfossStatus AND WORD#16#0800) <> WORD#0;
    DanfossFault := (DanfossStatus AND WORD#16#0008) <> WORD#0;
    ```

    It counts the running drives and the faults, tags the last fault with its maker, 16#10000000
    for ABB, 16#20000000 for Danfoss and 16#30000000 for Siemens, and lets the drives run only
    without a fault.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/mixed_vendor_vfd_adapter/oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/mixed_vendor_vfd_adapter/oop
    PASS [1/3] TEST_PROGRAM::CellReadsEachMakersStatusWord (src/Tests.st) [0ms]
    PASS [2/3] TEST_PROGRAM::CellSeesAFaultAtRest (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::AdaptersReadTheirMakersBits (src/Tests.st) [0ms]
    3 passed, 0 failed, 0 errors (7264ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `VendorDriveAdapter` keeps a drive's status word and
   answers `IsRunning` and `HasFault` from it with the masks its maker's adapter gives:

    ```st
    FUNCTION_BLOCK DanfossFc302Adapter EXTENDS VendorDriveAdapter
    METHOD PUBLIC OVERRIDE RunningMask : WORD
    RunningMask := WORD#16#0800;
    END_METHOD
    ```

    `MotorCell` knows the three drives only as `IMotorDrive`: it counts the faults of all three
    first, then commands or stops each. A stop command does not pretend that a drive has stopped;
    only its status word says so. `Main` reads the three status words from the fieldbus.

5. Read `CellReadsEachMakersStatusWord` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs for 30 cycles, 3 s of
   simulated time, and plays the drives: ready and stopped, ramping up after the run command, then at
   speed.

## What happened

**Ready is not a fault.** Until cycle 10 all three drives are ready and stopped: ABB 16#0233,
Danfoss 16#0207, Siemens 16#0233. None runs and none has tripped, although the Danfoss word has bit
1, drive ready, set. The first Try-it puts back this example's Danfoss fault bit, and the ready
drive counts as a fault while the tripped one in the second test does not.

**Ramping is running.** The run command comes in cycle 10. From cycle 11 the drives ramp up,
running but not yet at speed: ABB 16#0237, Danfoss 16#0E07 with bit 11 set but bit 8, speed =
reference, not yet, and Siemens 16#0337 with bit 2 set but bit 10, speed reached, not yet. All three
run. The second Try-it puts back this example's Danfoss running bit, and the ramping drive counts
as stopped. From cycle 15 the drives are at speed, and when the pull cord is pulled in cycle 30 the
cell stops them.

**A fault at rest.** In the second test the Danfoss drive trips in cycle 5 while the cell stands
still, 16#0208, bit 3. The fault counts at once, tagged 16#20000000, and the run command in cycle 10
does not start the cell. This example used to read its drives only through a test helper, so the
running program never saw a status word at all.

```mermaid
sequenceDiagram
    participant Main
    participant C as Cell (MotorCell)
    participant D as Drives (IMotorDrive)
    Main->>C: ReadStatus(ABB, Danfoss, Siemens words)
    Main->>C: Update(run command, pull cord, speed)
    C->>D: HasFault, FaultCode, each drive
    C->>D: Command(speed) or Stop(), each drive
    D-->>C: IsRunning, from its maker's bits
```

## Try it yourself

- Put back this example's Danfoss fault bit in the classic cell: in `non-oop/src/Main.st`, change
  `DanfossFault := (DanfossStatus AND WORD#16#0008) <> WORD#0;` to
  `DanfossFault := (DanfossStatus AND WORD#16#0002) <> WORD#0;` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/mixed_vendor_vfd_adapter/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicCellReadsEachMakersStatusWord src/Tests.st:37 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0, actual 1 (cycle 9, t = T#800ms)
    FAIL [2/2] TEST_PROGRAM::ClassicCellSeesAFaultAtRest src/Tests.st:70 [0ms]
        reason   : ASSERT_EQUAL failed: expected 1, actual 0 (cycle 5, t = T#400ms)
    0 passed, 2 failed, 0 errors (6162ms)
    ```

    Bit 1 is drive ready: the healthy drive alarms and the tripped one does not. Change it back
    afterwards.
- Put back this example's Danfoss running bit in the OOP adapter: in `oop/src/Main.st`, change
  `RunningMask := WORD#16#0800;` to `RunningMask := WORD#16#0100;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/mixed_vendor_vfd_adapter/oop
    ```

    ```text
    FAIL [1/3] TEST_PROGRAM::CellReadsEachMakersStatusWord src/Tests.st:46 [0ms]
        reason   : ASSERT_EQUAL failed: expected 3, actual 2 (cycle 12, t = T#1100ms)
    FAIL [3/3] TEST_PROGRAM::AdaptersReadTheirMakersBits src/Tests.st:101 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE
    1 passed, 2 failed, 0 errors (7279ms)
    ```

    Bit 8 is speed = reference: a drive that ramps up does not count as running. Change it back
    afterwards.
- Add an adapter for a drive whose status word follows the CiA 402 profile, and look up which of its
  bits mean operation enabled and fault before you write its masks.

## Reference

- Patterns used: [adapter](../../../docs/guides/oop-concepts-in-st.md#adapter), with
  [inheritance](../../../docs/guides/oop-concepts-in-st.md#inheritance) and
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- The bits: the ABB Drives profile of the ACS580 (status word bits 2 RDY_REF and 3 TRIPPED), the
  Danfoss FC profile (Danfoss's VLT PROFINET MCA 120 programming guide, section 4.11.3, status word
  bits 3, trip, and 11, in operation), and the PROFIdrive status word ZSW1 of the Siemens G120 (bits
  2, operation enabled, and 3, fault present).
- What the example leaves out: each maker's control word, which a real cell writes to start, stop
  and reset its drive; the drives' own fault numbers, read from their parameters; and the actual
  speeds, which the adapters can carry but the cell does not use.
- When not to use this: a cell whose drives all come from one maker, where one function block reads
  them all.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interface, the adapters, the cell and `Main`, and `oop/src/Tests.st`, the OOP project. The OOP
  project's `io.toml` declares two Modbus RTU segments (slaves 61 and 62 on `loop://mixed-vfd-segment-a`
  and `-b`) and an MQTT broker at `127.0.0.1:1883`, and its safe state stops the drives at speed 0;
  its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Cell.RunCommand` | `%IX0.0` | IN |
| `Cell.PullCordOk` | `%IX0.1` | IN |
| `Cell.SpeedSetpointRaw` | `%IW2` | IN |
| `Cell.AbbStatusWord` | `%IW4` | IN |
| `Cell.DanfossStatusWord` | `%IW6` | IN |
| `Cell.SiemensStatusWord` | `%IW8` | IN |
| `Cell.AnyFaultOut` | `%QX0.0` | OUT |
| `Cell.RunDrivesOut` | `%QX0.1` | OUT |
| `Cell.SpeedReferenceRaw` | `%QW2` | OUT |
