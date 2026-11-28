# Closed-Loop Polymorphism: A PI or a PID Behind One Interface

A valve holds a line's pressure at 7 bar, under a PI or a PID controller. Run the classic version,
which chooses between OSCAT's `CTRL_PI` and `CTRL_PID` with an `IF`, and the OOP version, which
holds the OSCAT OOP library's `PiController` or `PidController` in one `IClosedLoopController`, `Loop`.
Both run against the same simulated pressure loop and settle in tests that run in simulated time.
You learn what polymorphism buys a control program, and what the integral of a PI controller does.

## What you learn

- Polymorphism: the OOP version calls `Loop.Update` on an `IClosedLoopController`, and
  whether a PI or a PID answers is decided in one place; the code that uses the controller does not
  change.
- The integral removes the lasting error: with the integral the loop settles at the setpoint;
  without it, the small gain balances the loop far below the setpoint.
- A test can run a loop for minutes of simulated time in a moment, as each cycle advances the PLC's
  clock by 100 ms.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/closed_loop_polymorphism/non-oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/closed_loop_polymorphism/non-oop
    PASS [1/3] TEST_PROGRAM::ClosedLoopClassicBranchesBetweenPiAndPid (src/Tests.st) [0ms]
    PASS [2/3] TEST_PROGRAM::ClosedLoopClassicPiHoldsThePressure (src/Tests.st) [5ms]
    PASS [3/3] TEST_PROGRAM::ClosedLoopClassicPidHoldsThePressure (src/Tests.st) [5ms]
    3 passed, 0 failed, 0 errors (5685ms)
    ```

2. Read the classic control, `ClassicPressureControl` in `non-oop/src/Main.st`, which `Main` calls
   once per 100 ms scan. It reads the simulated pressure, calls `CTRL_PID` (gain 1.5 % per bar,
   integral time 1 s, derivative time 0.2 s) or `CTRL_PI` (gain 1.5 % per bar, integral gain 1.0)
   with all their inputs, and passes the valve command to the loop:

    ```st
    IF UsePid THEN
        PidLoop(
            ACT := PressureBar,
            SET_POINT := REAL#7.0,
    ```

    `PressureLoopModel`, at the top of the file, is the simulated loop: the pressure settles in a
    5 s lag towards 10 bar times the valve's opening, starting from 4 bar.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/closed_loop_polymorphism/oop
    ```

    ```text
    Running 4 ST test(s) in examples/OSCAT/closed_loop_polymorphism/oop
    PASS [1/4] TEST_PROGRAM::ClosedLoopOopSubstitutePiAndPidBehindOneInterface (src/Tests.st) [0ms]
    PASS [2/4] TEST_PROGRAM::ClosedLoopOopSwappingControllersDoesNotMixState (src/Tests.st) [0ms]
    PASS [3/4] TEST_PROGRAM::ClosedLoopOopPiHoldsThePressure (src/Tests.st) [6ms]
    PASS [4/4] TEST_PROGRAM::ClosedLoopOopPidHoldsThePressure (src/Tests.st) [6ms]
    4 passed, 0 failed, 0 errors (9196ms)
    ```

4. Read the keystone, `PressureControl.Update` in `oop/src/Main.st`. The choice is made once, and
   the rest of the method does not know which controller it calls:

    ```st
    IF UsePid THEN
        Loop := PidLoop;
    ELSE
        Loop := PiLoop;
    END_IF;
    PressureBarValue := Line.PressureBar;
    ValveCommandValue := Loop.Update(Actual := PressureBarValue, Target := REAL#7.0);
    CommandLimitedValue := Loop.Limited;
    Line(ValvePercent := ValveCommandValue);
    ```

    `Line` is the simulated pressure loop. `Initialize` configures both library controllers once,
    with the same gains as the classic version; `Main` calls it in its first scan.

5. Read `ClosedLoopOopPiHoldsThePressure` at the end of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs once per 100 ms cycle in
   simulated time and checks, at 120 s, the pressure and the valve.

## What happened

**Where the loop settles.** The pressure settles at 10 bar times the valve's fraction, so 7 bar
needs the valve 70 % open, and both tests find 7 bar within 0.1 bar and the valve within 1 % of
70 % at 120 s. With the loop's gain of 0.1 bar per % and its 5 s lag, both closed loops are damped
second-order loops that settle in about 35 s.

**What the integral does.** The gain alone gives 1.5 % of valve per bar of error, and the loop
gives back 0.1 bar per %: without the integral, the pressure P settles where
10 * 1.5 * (7 - P) / 100 = P, at 0.91 bar, as the first Try-it shows. The integral keeps opening
the valve while any error remains, until the pressure reaches 7 bar.

**One call for both controllers.** The classic version writes two full calls, one per controller,
and every new kind of controller adds a branch with its own call. The OOP version writes one call
on the interface. The first OOP test puts each controller behind the interface in manual at 42 %
and gets 42 % from both; the second swaps them back and forth in one interface variable.

```mermaid
sequenceDiagram
    participant Main
    participant C as PressureControl
    participant K as Loop (IClosedLoopController)
    participant L as Line (PressureLoopModel)
    Main->>C: Initialize(), in the first scan
    loop every 100 ms scan
        Main->>C: Update(UsePid)
        C->>C: Loop := PidLoop or PiLoop
        C->>K: Update(Actual := pressure, Target := 7.0)
        K-->>C: valve command, 0 to 100 %
        C->>L: ValvePercent
    end
```

## Try it yourself

- Take the integral out of the classic PI controller: in `non-oop/src/Main.st`, change
  `KI := REAL#1.0,` to `KI := REAL#0.0,` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/closed_loop_polymorphism/non-oop
    ```

    ```text
    FAIL [2/3] TEST_PROGRAM::ClosedLoopClassicPiHoldsThePressure src/Tests.st:55 [5ms]
    2 passed, 1 failed, 0 errors (5621ms)
    ```

    The reason names the pressure at 120 s, about 0.91 bar, as worked out above. Change it back
    afterwards.
- Put the PID behind both choices: in `oop/src/Main.st`, change `Loop := PiLoop;` to
  `Loop := PidLoop;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/closed_loop_polymorphism/oop
    ```

    ```text
    PASS [3/4] TEST_PROGRAM::ClosedLoopOopPiHoldsThePressure (src/Tests.st) [6ms]
    4 passed, 0 failed, 0 errors (9074ms)
    ```

    The PI test now runs the PID, and it still settles: nothing but the one assignment changed.
    Change it back afterwards.
- Add a third controller, a two-point controller that implements `IClosedLoopController`, and
  compare how its pressure moves in a test that records it every second.

## Reference

- Patterns used: [polymorphism](../../../docs/guides/oop-concepts-in-st.md#polymorphism),
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests". OSCAT's controllers:
  the [OSCAT library guide](../../../docs/guides/OSCAT_LIBRARY_GUIDE.md); the chiller example,
  `../chiller_temperature_pid`, shows a cooling loop, whose gain is negative.
- What the example leaves out: a pressure line (`PressureLoopModel` is a first-order lag,
  simulated), a bumpless switch between the controllers while the loop runs (each keeps its own
  integral), and tuning.
- When not to use this: one controller that will not change, where the classic call is as short.
- Files: `non-oop/src/Main.st` (the loop model, the control and `Main`) and `non-oop/src/Tests.st`,
  the classic project; `oop/src/Main.st` (the loop model, the control composed of library objects
  and `Main`) and `oop/src/Tests.st`, the OOP project. Neither project binds inputs or outputs.
