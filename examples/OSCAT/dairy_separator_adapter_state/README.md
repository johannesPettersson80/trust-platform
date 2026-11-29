# Dairy Separator: Spin Up, Separate, Clean, and Stop on a Fault

A dairy separator spins its bowl at more than 6000 rpm to separate cream from skim milk. Run the
classic version, one function block with a state number, and the OOP version, in which an adapter
per drive maker reads the drive's status word and an object per state picks the next one. Then watch
tests in simulated time spin the bowl up, produce, discharge, clean, stop, fault and reset. You learn
which bits of the ABB and Siemens status words mean running and a fault, why a separator is cleaned
at full speed, and why a reset must never restart the bowl.

## What you learn

- The ABB Drives profile and the PROFIdrive status word ZSW1 both put running at bit 2 (RDY_REF,
  operation enabled) and a fault at bit 3 (TRIPPED, fault present). This example read its Siemens
  drive's running from bit 10, which in ZSW1 only says that a comparison speed is reached, so a bowl
  spinning up read as stopped.
- A separator is cleaned in place at full speed with the feed closed, so cleaning starts from
  production, or once the bowl is at speed, never at rest. This example opened the CIP valve at rest,
  and its OOP version stopped the drive to clean. Its classic program opened the discharge and CIP
  valves straight from the operator's requests, in every state.
- A fault stops the drive and keeps its cause in the fault code until a reset, once the cause has
  gone. The reset leaves the separator idle until start is pressed again. This example could never
  leave its fault state, nor stop the bowl with the start command, and neither of its programs had an
  output to run the drive.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/dairy_separator_adapter_state/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/dairy_separator_adapter_state/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicSeparatorSpinsUpProducesCleansAndStops (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::ClassicSeparatorFaultHoldsUntilReset (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6369ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicDairySeparator` reads both makers'
   status words with the same bits:

    ```st
    DriveRunning := (StatusWord AND WORD#16#0004) <> WORD#0;
    DriveFault := (StatusWord AND WORD#16#0008) <> WORD#0;
    ```

    It keeps its state in `StateId`: idle 0, spin-up 10, production 20, discharge 30, cleaning 40
    and fault 90. The bowl is at speed while the drive runs and the speed sensor reads at least
    6000 rpm. A press of start, the rising edge that the standard function block `R_TRIG` detects,
    spins the bowl up, and the start command off stops it. Each valve opens only in its own state,
    and the drive runs in spin-up, production, discharge and cleaning.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/dairy_separator_adapter_state/oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/dairy_separator_adapter_state/oop
    PASS [1/3] TEST_PROGRAM::SeparatorSpinsUpProducesCleansAndStops (src/Tests.st) [0ms]
    PASS [2/3] TEST_PROGRAM::SeparatorFaultHoldsUntilReset (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::AdaptersReadTheirMakersBits (src/Tests.st) [0ms]
    3 passed, 0 failed, 0 errors (8405ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. Each drive maker has an adapter implementing
   `ISeparatorDrive`, which names the bits as its maker does:

    ```st
    VAR CONSTANT
        ZSW1_OPERATION_ENABLED : WORD := WORD#16#0004;
        ZSW1_FAULT_PRESENT : WORD := WORD#16#0008;
    END_VAR
    ```

    A run command goes to the drive, but only the status word says whether the drive runs. Each
    state, `IdleState` to `FaultState`, implements `ISeparatorState` and names the next state.
    `SeparatorController` knows the drive and the states only by their interfaces. It runs the drive
    and opens the valve of its state, and it keeps the code of the fault that stopped it.
    `Main` sets the separator up in its first scan.

5. Read `SeparatorSpinsUpProducesCleansAndStops` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#50ms'}`, the task's cycle, and `TEST_FINISHED()`, it runs for 140
   cycles, 7 s of simulated time. It plays a Siemens drive: while the run command is on, the bowl
   gains 100 rpm a scan.

## What happened

**Spin-up, production, discharge, cleaning, stop.** Cleaning and a discharge are selected at rest in
cycles 1 to 5: no valve opens. Start is pressed in cycle 10, and the bowl spins up. In cycle 40 it
turns at 3000 rpm and the drive runs, its status word 16#0337 with bit 2 set but not bit 10. In cycle
70 it reaches 6000 rpm, and production opens the feed valve. A discharge request in cycles 100 to 103
discharges with the feed closed. Cleaning selected from cycle 120 closes the feed and opens the CIP
valve, with the drive still running. The start command off in cycle 140 stops the drive and closes
every valve. The second Try-it puts back this example's Siemens bit, and the drive reads as stopped
while the bowl spins up.

**A fault holds until a reset, and the reset does not restart.** The second test plays an ABB drive
with start held from cycle 1: production from cycle 2.
- A vibration of 9.5 mm/s in cycle 10 is a fault: the drive stops, the feed closes, and the fault
  code is ABB's tag with F1, 16#D00000F1. The vibration has gone from cycle 11, but the fault holds
  until the reset in cycle 15. The separator then stays idle although start is still held; it takes
  a new press, in cycle 21.
- In cycle 30 the bowl drops to 5800 rpm while producing: a loss of speed, 16#D00000F2.
- In cycle 40 the drive trips at rest, 16#0238, with ABB's fault 16#2310, overcurrent: 16#D0002310.
  A reset in cycle 45, while the drive is still tripped, changes nothing.

The first Try-it starts on the level of the start command, and the reset in cycle 15 restarts the
bowl by itself.

**The makers' fault numbers.** `AdaptersReadTheirMakersBits` decodes each maker's words. A Siemens
drive reports fault F07801, motor overcurrent, as the number 7801, 16#1E79, and its adapter tags it
16#50001E79. A run command alone does not make a drive run.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> SpinUp: start pressed
    SpinUp --> Production: at speed
    SpinUp --> Cleaning: at speed, cleaning selected
    Production --> Discharge: discharge requested
    Discharge --> Production: request over
    Production --> Cleaning: cleaning selected
    Cleaning --> Production: cleaning over
    Production --> Idle: start off, as from spin-up, discharge and cleaning
    Production --> Fault: speed lost, or a drive fault or high vibration from any state
    Fault --> Idle: reset, once the cause has gone
```

## Try it yourself

- Start on the level of the start command in the classic block: in `non-oop/src/Main.st`, change
  `IF StartPressed.Q THEN` to `IF StartCommand THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/dairy_separator_adapter_state/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::ClassicSeparatorFaultHoldsUntilReset src/Tests.st:121 [0ms]
        reason   : ASSERT_EQUAL failed: expected 0, actual 20 (cycle 19, t = T#900ms)
    1 passed, 1 failed, 0 errors (6589ms)
    ```

    The reset in cycle 15 restarts the bowl, and by cycle 19 it produces again without anyone
    pressing start. Change it back afterwards.
- Put back this example's Siemens running bit in the OOP adapter: in `oop/src/Main.st`, change
  `ZSW1_OPERATION_ENABLED : WORD := WORD#16#0004;` to
  `ZSW1_OPERATION_ENABLED : WORD := WORD#16#0400;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/dairy_separator_adapter_state/oop
    ```

    ```text
    FAIL [1/3] TEST_PROGRAM::SeparatorSpinsUpProducesCleansAndStops src/Tests.st:45 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 40, t = T#1950ms)
    FAIL [3/3] TEST_PROGRAM::AdaptersReadTheirMakersBits src/Tests.st:168 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE
    1 passed, 2 failed, 0 errors (8388ms)
    ```

    Bit 10 is the comparison speed: a drive spinning the bowl up reads as stopped. Change it back
    afterwards.
- Add a time limit to the spin-up: a bowl that has not reached its speed within 2 s is a fault.
  Work out in which cycle the first test's bowl would trip.

## Reference

- Patterns used: [adapter](../../../docs/guides/oop-concepts-in-st.md#adapter) and
  [state](../../../docs/guides/oop-concepts-in-st.md#state), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- The bits: the ABB Drives profile (status word bits 2, RDY_REF, and 3, TRIPPED) and the PROFIdrive
  status word ZSW1 of the Siemens drive (bits 2, operation enabled, 3, fault present, and 10,
  comparison speed reached). The fault numbers: ABB's 2310, overcurrent, and Siemens's F07801, motor
  overcurrent.
- What the example leaves out:
  - each maker's control word, of which the run command here is one bit;
  - a time limit on the spin-up;
  - the water that pushes the product out before cleaning, and the discharges a cleaning program
    makes;
  - watching the coasting bowl until it stands still, which an interlock on the bowl's hood needs.
- When not to use this: a separator whose maker supplies its own control unit, as most do, where the
  PLC only sends commands and reads states.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interfaces, the adapters, the states, the controller and `Main`, and `oop/src/Tests.st`, the
  OOP project. Both programs read the bowl's speed in rpm from a speed sensor and the vibration in
  tenths of a mm/s. The OOP project's `io.toml` declares a Modbus RTU link (unit 41 on
  `/dev/ttyUSB4`) and an MQTT broker at `127.0.0.1:1883`, and its safe state closes the three valves
  and drops the drive's run command; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Separator.StartCommand` | `%IX0.0` | IN |
| `Separator.DischargeRequest` | `%IX0.1` | IN |
| `Separator.CipMode` | `%IX0.2` | IN |
| `Separator.UseSiemensDrive` | `%IX0.3` | IN |
| `Separator.FaultReset` | `%IX0.4` | IN |
| `Separator.StatusWordRaw` | `%IW2` | IN |
| `Separator.SpeedFeedbackRaw` | `%IW4` | IN |
| `Separator.VibrationRaw` | `%IW6` | IN |
| `Separator.FaultRaw` | `%IW8` | IN |
| `Separator.FeedValveOut` | `%QX0.0` | OUT |
| `Separator.DischargeValveOut` | `%QX0.1` | OUT |
| `Separator.CipValveOut` | `%QX0.2` | OUT |
| `Separator.DriveRunOut` | `%QX0.3` | OUT |
