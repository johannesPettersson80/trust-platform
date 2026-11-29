# Tank Level PID: A Level Loop That Settles

A process tank's level is held at 75 % by its inlet valve, while a gravity outlet drains it. Run
the classic version, which wires OSCAT's `CTRL_PID`, and the OOP version, which uses the OSCAT OOP
library's `PidController`, and watch a test in simulated time fill a simulated tank from 42 % to
its target. You learn where a level loop settles, what the integral does that the gain cannot,
and how a too-fast integral makes the level overshoot.

## What you learn

- The tank settles at 1.25 times the valve's opening, so 75 % needs 60 %: the controller's
  integral moves the valve until there, whatever the gain.
- The gain alone cannot do it: without the integral the level stops where the gain's push equals
  what the tank needs, about 54 %.
- A fast integral overshoots: with an integral time of 1 s the level rises to almost 80 % before it
  settles; 10 s brings it up with less than 1 % of overshoot.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/tank_level_pid/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/tank_level_pid/non-oop
    PASS [1/2] TEST_PROGRAM::TankLevelPidClassicUsesOscatPidDirectly (src/Tests.st) [0ms]
    PASS [2/2] TEST_PROGRAM::TankLevelPidClassicHoldsTheTargetLevel (src/Tests.st) [6ms]
    2 passed, 0 failed, 0 errors (5492ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `TankLevelModel` is the simulated tank:

    ```st
    LevelPercent := LevelPercent + (REAL#1.25 * LIMIT(REAL#0.0, ValvePercent, REAL#100.0) - LevelPercent) * REAL#0.1 / REAL#20.0;
    ```

    Called once per 100 ms scan, it moves the level a two-hundredth of the way to 1.25 times the
    valve's opening: a first-order lag of 20 s. `ClassicTankLevelControl` advances the tank with the
    last command and runs `CTRL_PID` in automatic (`KP := 2.0`, `TN := 10.0`, limits 0 to 100 %)
    towards the target.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/tank_level_pid/oop
    ```

    ```text
    Running 8 ST test(s) in examples/OSCAT/tank_level_pid/oop
    PASS [1/8] TEST_PROGRAM::TankLevelPidComponentMatchesClassicPid (src/Tests.st) [0ms]
    PASS [2/8] TEST_PROGRAM::TankLevelPidStaysInManualOverrideAcrossCycles (src/Tests.st) [0ms]
    PASS [3/8] TEST_PROGRAM::TankLevelPidClampsOutputAtHighLimit (src/Tests.st) [0ms]
    PASS [4/8] TEST_PROGRAM::TankLevelPidClampsOutputAtLowLimit (src/Tests.st) [0ms]
    PASS [5/8] TEST_PROGRAM::TankLevelPidManualOutputRespectsLimits (src/Tests.st) [0ms]
    PASS [6/8] TEST_PROGRAM::TankLevelPidInstancesAreIndependent (src/Tests.st) [0ms]
    PASS [7/8] TEST_PROGRAM::TankLevelPidGainsCanBeRetunedMidRun (src/Tests.st) [0ms]
    PASS [8/8] TEST_PROGRAM::TankLevelPidHoldsTheTargetLevel (src/Tests.st) [7ms]
    8 passed, 0 failed, 0 errors (8536ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `TankLevelControl` configures its `PidController` in
   `Initialize`, with the gains in a `PidGains` record, and `Update` runs the loop:

    ```st
    Tank(ValvePercent := CommandValue, StartPercent := REAL#42.0);
    LevelValue := Tank.LevelPercent;
    CommandValue := TankController.Update(Actual := LevelValue, Target := TargetLevelPercent);
    ```

    `Main` calls `Initialize` in its first scan and `Update` in every scan, with a target of 75 %.

5. Read `TankLevelPidHoldsTheTargetLevel` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs the loop for 1,200
   cycles, 120 s of simulated time, and keeps the highest level it saw.

## What happened

**The loop settles where the tank says.** After 120 s the level is at 75 % within 0.1 and the valve
at 60 % within 1: the only opening at which 1.25 times the valve equals the target. On the way, the
level rises to 75.9 % and comes back, worked out from the tank's and the controller's equations
before the test was written. This example used to hold the controller in manual at 35 % against a
level that never moved.

**What the integral does.** The second Try-it gives the OOP controller an integral time of 1,000 s,
so slow that it hardly acts: the level is at 55.3 % after 120 s. With the gain alone it would
settle where 2 × (75 − L) × 1.25 = L, at 53.6 %, because the gain needs an error to push at all;
the slow integral has added less than 2 % in two minutes.

**A fast integral.** The first Try-it shortens the classic integral time to 1 s, as this example
had it: the level overshoots past 77 %, to almost 80 %, before it settles. The test keeps the
highest level and fails on it.

**Blocks or components.** The classic control passes the gains to `CTRL_PID` in every call; the
OOP control configures its controller once, and its tests show the controller's manual mode, its
limits and a retune while it runs.

```mermaid
sequenceDiagram
    participant Main
    participant C as Control (TankLevelControl)
    participant P as TankController (PidController)
    participant T as Tank (TankLevelModel)
    Main->>C: Update(TargetLevelPercent := 75)
    C->>T: the last valve command
    T-->>C: the level
    C->>P: Update(level, 75)
    P-->>C: the inlet valve's opening
```

## Try it yourself

- Make the classic integral fast: in `non-oop/src/Main.st`, change `TN := REAL#10.0,` to
  `TN := REAL#1.0,` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/tank_level_pid/non-oop
    ```

    ```text
    FAIL [2/2] TEST_PROGRAM::TankLevelPidClassicHoldsTheTargetLevel src/Tests.st:44 [5ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 1200, t = T#119900ms)
    1 passed, 1 failed, 0 errors (5461ms)
    ```

    The level went above 77 % on its way to 75 %. Change it back afterwards.
- Take the OOP controller's integral away: in `oop/src/Main.st`, change `Gains.Tn := REAL#10.0;` to
  `Gains.Tn := REAL#1000.0;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/tank_level_pid/oop
    ```

    ```text
    FAIL [8/8] TEST_PROGRAM::TankLevelPidHoldsTheTargetLevel src/Tests.st:242 [7ms]
        reason   : ASSERT_NEAR failed: expected 75, actual 55.30177307128906, delta 0.10000000149011612, diff 19.698226928710938 (cycle 1200, t = T#119900ms)
    7 passed, 1 failed, 0 errors (8515ms)
    ```

    The gain alone leaves the level far below its target. Change it back afterwards.
- Drain the tank harder: let the outlet halve the level the tank settles at for the same opening,
  and work out the opening for 75 % before you check whether the valve can still reach it.

## Reference

- Patterns used: [composition](../../../docs/guides/oop-concepts-in-st.md#composition): the
  control holds a controller and the simulated tank.
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: a real level transmitter and valve (the tank is a model in the
  program), high and low level alarms, a dry-run interlock, and a bumpless switch to manual.
- When not to use this: a tank kept between two switches by an on-off pump, where a PID is not
  needed.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the tank, the control and `Main`, and `oop/src/Tests.st`, the OOP project. Neither project binds
  inputs or outputs. The tank is a simulation.
