# Filling line: a level controller across several files

Run a filling line whose controller keeps a tank's level inside a band, drive its inputs from the
command line and read what the valves and the pump do. You learn how a project is split over
files, how a program drives devices through interfaces, and how a dead band and a start/stop
seal-in behave.

## What you learn

- A project can be split over several files: types, interfaces, function blocks, a program and a
  configuration. `trust-runtime build` reads every file of `src` and builds them as one program.
- An interface names the methods and properties a device offers. `Main` drives the valves and the
  pump only through the interfaces `IValve` and `IPump`, so another function block that implements
  them can take the place of `ValveActuator` or `PumpDrive` (specification 04, section 6).
- A level controller with a dead band fills below the band around its target, drains above it and
  does neither inside it.
- A start/stop seal-in keeps the line running after Start is released, until Stop.

## What you need

- This repository, whose `examples/filling_line` you copy, and `trust-runtime` and `trust-lsp`, from
  the truST extension for VS Code or a release archive, on the `PATH`.
- The truST toolchain, which compiles the program in step 3: the extension installs it on its first
  build, and beside the tools of a release archive `trust-runtime toolchain install` installs it
  once.
- Linux or macOS, whose shell runs the commands below, and two terminals. About 20 minutes.

## Step by step

1. From the root of the repository, copy the example into a folder of its own:

    ```bash
    rm -rf /tmp/trust-filling-line
    mkdir /tmp/trust-filling-line
    cp -R examples/filling_line /tmp/trust-filling-line/example
    cd /tmp/trust-filling-line/example
    ```

2. Read the seven files of `src`:

    - `Types.st` declares the controller's modes, `LevelMode : (Stopped, Filling, Draining)`.
    - `Interfaces.st` declares `IValve`, with the methods `Open` and `Close` and the property
      `IsOpen`, and `IPump`, with `Start`, `Stop`, `IsRunning` and `Speed`.
    - `ValveActuator.st` and `PumpDrive.st` declare the function blocks that implement them:
      `FUNCTION_BLOCK ValveActuator IMPLEMENTS IValve`.
    - `LevelController.st` decides the mode from the level, the target 70 % and the dead band 5 %,
      while the line runs.
    - `Main.st` reads the level, calls the controller and drives two valves and the pump through
      the interfaces:

        ```st
        Fill := FillValve;
        Drain := DrainValve;
        Pump := TransferPump;

        IF Ctrl.FillCmd THEN
            Fill.Open();
            Drain.Close();
            Pump.Speed := INT#800;
            Pump.Start();
        ```

    - `Configuration.st` runs `MainProgram` as `P1` every 50 ms and gives its variables their
      addresses:

        | Address | Variable | What it is |
        | --- | --- | --- |
        | `%IX0.0` | `StartCmd` | the Start command |
        | `%IX0.1` | `StopCmd` | the Stop command |
        | `%IW2` | `LevelRaw` | the level, in tenths of a percent |
        | `%QX0.0` | `FillValveOut` | the fill valve |
        | `%QX0.1` | `DrainValveOut` | the drain valve |
        | `%QW2` | `PumpSpeedOut` | the pump's speed |

3. Check the project and build it:

    ```bash
    trust-lsp check --project .
    ```

    ```text
    trust-lsp check: 0 error(s), 0 warning(s) in 7 file(s)
    ```

    ```bash
    trust-runtime build --project . --sources src
    ```

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 19988 bytes: code 11014, read-only data 4, starting memory 104
    ```

    The build reads all seven files and writes one program image, here on an x86-64 Linux
    computer, and then names its memory figure, the key that signed it and its seven sources.

4. Start the runtime in this terminal:

    ```bash
    trust-runtime run --project .
    ```

    It runs `P1` every 50 ms with the simulated I/O driver of `io.toml`, which leaves the inputs to
    you, and keeps running. Open a second terminal in `/tmp/trust-filling-line/example` and read
    the level, the controller and the outputs. The first line names the scan the values come
    from, the runtime's time then in nanoseconds, its state and the quality of the values:

    ```bash
    trust-runtime ctl --project . read P1.LevelPct P1.Ctrl.Running P1.Ctrl.Mode P1.FillValveOut P1.DrainValveOut P1.PumpSpeedOut
    ```

    ```text
    scan=100 time_ns=5000205859 state=running quality=good
    P1.LevelPct : REAL = 0.0
    P1.Ctrl.Running : BOOL = false
    P1.Ctrl.Mode : LevelMode = "Stopped"
    P1.FillValveOut : BOOL = false
    P1.DrainValveOut : BOOL = false
    P1.PumpSpeedOut : INT = 0
    ```

    The line has not been started, so nothing moves.

5. Switch Start on and set the level to 50 %, 500 tenths. Each write answers `"ok":true` with the
    status `queued`: the runtime writes the input at the start of the next scan.

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . io-write %IW2 500
    trust-runtime ctl --project . read P1.LevelPct P1.Ctrl.Running P1.Ctrl.Mode P1.FillValveOut P1.DrainValveOut P1.PumpSpeedOut
    ```

    ```text
    scan=222 time_ns=11100214409 state=running quality=good
    P1.LevelPct : REAL = 50.0
    P1.Ctrl.Running : BOOL = true
    P1.Ctrl.Mode : LevelMode = "Filling"
    P1.FillValveOut : BOOL = true
    P1.DrainValveOut : BOOL = false
    P1.PumpSpeedOut : INT = 800
    ```

    The level is below the band of 65 % to 75 %, so the controller fills: the fill valve opens and
    the pump runs at 800.

6. Switch Start off again, as a push button springs back:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 false
    trust-runtime ctl --project . read P1.LevelPct P1.Ctrl.Running P1.Ctrl.Mode P1.FillValveOut P1.DrainValveOut P1.PumpSpeedOut
    ```

    ```text
    scan=304 time_ns=15200196764 state=running quality=good
    P1.LevelPct : REAL = 50.0
    P1.Ctrl.Running : BOOL = true
    P1.Ctrl.Mode : LevelMode = "Filling"
    P1.FillValveOut : BOOL = true
    P1.DrainValveOut : BOOL = false
    P1.PumpSpeedOut : INT = 800
    ```

    The line keeps running and filling: Start sealed itself in.

7. Raise the level into the band, then above it:

    ```bash
    trust-runtime ctl --project . io-write %IW2 700
    trust-runtime ctl --project . read P1.LevelPct P1.Ctrl.Running P1.Ctrl.Mode P1.FillValveOut P1.DrainValveOut P1.PumpSpeedOut
    ```

    ```text
    scan=386 time_ns=19300186251 state=running quality=good
    P1.LevelPct : REAL = 70.0
    P1.Ctrl.Running : BOOL = true
    P1.Ctrl.Mode : LevelMode = "Stopped"
    P1.FillValveOut : BOOL = false
    P1.DrainValveOut : BOOL = false
    P1.PumpSpeedOut : INT = 0
    ```

    ```bash
    trust-runtime ctl --project . io-write %IW2 900
    trust-runtime ctl --project . read P1.LevelPct P1.Ctrl.Running P1.Ctrl.Mode P1.FillValveOut P1.DrainValveOut P1.PumpSpeedOut
    ```

    ```text
    scan=468 time_ns=23400180334 state=running quality=good
    P1.LevelPct : REAL = 90.0
    P1.Ctrl.Running : BOOL = true
    P1.Ctrl.Mode : LevelMode = "Draining"
    P1.FillValveOut : BOOL = false
    P1.DrainValveOut : BOOL = true
    P1.PumpSpeedOut : INT = 600
    ```

    At 70 % the line still runs, but neither valve is open and the pump stands. At 90 % the
    controller drains: the drain valve opens and the pump runs at 600.

8. Press Stop, switch it off again and lower the level to 50 %:

    ```bash
    trust-runtime ctl --project . io-write %IX0.1 true
    trust-runtime ctl --project . io-write %IX0.1 false
    trust-runtime ctl --project . io-write %IW2 500
    trust-runtime ctl --project . read P1.LevelPct P1.Ctrl.Running P1.Ctrl.Mode P1.FillValveOut P1.DrainValveOut P1.PumpSpeedOut
    ```

    ```text
    scan=631 time_ns=31550149376 state=running quality=good
    P1.LevelPct : REAL = 50.0
    P1.Ctrl.Running : BOOL = false
    P1.Ctrl.Mode : LevelMode = "Stopped"
    P1.FillValveOut : BOOL = false
    P1.DrainValveOut : BOOL = false
    P1.PumpSpeedOut : INT = 0
    ```

    Stop ended the seal-in: the level is low again, but the line waits for the next Start.

9. Stop the runtime:

    ```bash
    trust-runtime ctl --project . shutdown --exit
    ```

    The runtime in the first terminal ends.

## What happened

**Several files, one program.** `trust-lsp.toml` names `src` as the project's sources, and the build
reads all of its files, in any order: a function block, an interface or a type may be used in a file
before or after the one that declares it.

**Interfaces.** `IValve` and `IPump` list what a valve and a pump offer, without code.
`IMPLEMENTS IValve` makes `ValveActuator` promise each of them, and the check reports a function
block that leaves one out. `Main` declares the instances `FillValve`, `DrainValve` and
`TransferPump` and the references `Fill`, `Drain` and `Pump`, whose types are the interfaces.
`Fill := FillValve;` makes `Fill` name that instance, and `Fill.Open()` calls `ValveActuator`'s
`Open` (specification 04, "Interface as Variable Type"). From there on `Main` uses only the
interfaces, so a pump of another kind needs a new function block that implements `IPump` and a
change to the one declaration `TransferPump : PumpDrive;`. IEC 61131-3 lets an interface list only
methods; the properties `IsOpen`, `IsRunning` and `Speed` are a truST extension, which CODESYS has
too.

**The dead band.** `Main` turns the raw level into percent, 0.1 % per count. `LevelController` fills
below `Target - DeadBand`, 65 %, drains above `Target + DeadBand`, 75 %, and does neither between,
so filling and draining never follow each other around the target.

**The seal-in.** `Running := (Running OR StartCmd) AND NOT StopCmd;` turns `Running` on with Start
and keeps it on through its own value, until Stop turns it off; Stop wins while both are on. While
`Running` is off the mode is `Stopped`, whatever the level.

**The profile.** `trust-lsp.toml` sets the `codesys` vendor profile, which keeps the IEC rules and
sets the formatter's defaults for Format Document in VS Code: an indent of four spaces and spaces
around operators.

## Try it yourself

- Move the target: set `Target : REAL := 60.0;` in `src/LevelController.st`, build and run again.
  With Start on and the level at 700 tenths, the controller now drains, since 70 % is above the
  band of 55 % to 65 %.
- Use another pump: copy `src/PumpDrive.st` to `src/SlowPump.st`, name its function block `SlowPump`
  and write `SpeedValue := MIN(Speed, INT#500);` in the `SET` of its `Speed`. Change only
  `TransferPump : PumpDrive;` in `src/Main.st` to `TransferPump : SlowPump;`, build and run: filling
  reads `P1.PumpSpeedOut` 500, and the rest of `Main` is as it was.
- Leave a method out: delete the method `Close` from `src/ValveActuator.st` and check the project.
  `trust-lsp check` reports `error[E208]: type 'ValveActuator' must implement method 'Close' from
  interface 'IValve'`, and the build refuses the project until the method is back.
- In VS Code, open `src/Interfaces.st`, right-click `IValve` and choose **Show Type Hierarchy**: it
  lists `ValveActuator` as its implementation.
- In VS Code, start the example in the simulator, change the target to 60.0 and run **truST: Update
  Running Simulation**. The program changes while it runs and every variable keeps its value,
  `Target` too, so the band stays at 65 % to 75 % (specification 44, section 12). A changed initial
  value takes effect when the program starts from scratch: at its next cold restart or start.

## Reference

- Specification 04, section 6: interfaces, `IMPLEMENTS` and variables of an interface type.
- Specification 44, section 12: what an online change keeps.
- `docs/public/start/program-in-vscode.md`: the editor features of truST, shown on this example.
- `docs/public/reference/config/vendor-profiles.md`: what each vendor profile changes.
