# Plant demo: a pump state machine with its screen

Run a pump controller written as a state machine, start it from the command line, watch it go
through its states and open its screen in a browser. You learn how a project is split into types, a
function block, a program and a configuration, how a `CASE` state machine and a timer work together,
and how a project brings a screen and the library that serves it.

## What you learn

- A project is split by job: the types in one file, the pump's logic in a function block, the
  program that wires the inputs to it, and the configuration with its tasks and addresses.
  `trust-runtime build` joins them into one program.
- A state machine is a `CASE` over an enumeration: the pump goes from `Idle` to `Starting` when it
  is enabled, and a `TON` timer holds it in `Starting` until it may run.
- A screen comes with the project: a second program calls the HMI library's `Hmi.Display` in a task
  of its own, and the runtime serves the screen at `/hmi`. The library is a package in the
  project's folder that `trust-lsp.toml` names as a dependency.

## What you need

- This repository, whose `examples/plant_demo` you copy, and `trust-runtime` and `trust-lsp`, from
  the truST extension for VS Code or a release archive, on the `PATH`.
- The truST toolchain, which compiles the program in step 3: the extension installs it on its first
  build, and beside the tools of a release archive `trust-runtime toolchain install` installs it
  once.
- Linux or macOS, whose shell runs the commands below, two terminals and a browser. About 20
  minutes.

## Step by step

1. From the root of the repository, copy the example into a folder of its own:

    ```bash
    rm -rf /tmp/trust-plant-demo
    mkdir /tmp/trust-plant-demo
    cp -R examples/plant_demo /tmp/trust-plant-demo/example
    cd /tmp/trust-plant-demo/example
    ```

2. Read the project's files:

    - `src/types.st` declares the pump's states, `PumpState : (Idle := 0, Starting := 1,
      Running := 2, Fault := 3)`, and two structures: the command `PumpCommand` (`Enable` and
      `TargetSpeed`) and the status `PumpStatus` (`Running`, `State`, `ActualSpeed`, `Alarm`).
    - `src/fb_pump.st` declares `PumpController`, the state machine. Enabled, it leaves `Idle` for
      `Starting` and starts its timer, and it stays in `Starting` until the timer's output `Q` says
      that `RampTime`, 1 s, has passed:

        ```st
        CASE Status.State OF
            PumpState#Idle:
                Status.State := PumpState#Starting;
                RampTimer(IN := TRUE, PT := RampTime);
            PumpState#Starting:
                RampTimer(IN := TRUE, PT := RampTime);
                IF RampTimer.Q THEN
                    Status.State := PumpState#Running;
        ```

    - `src/program.st` declares `PlantProgram`, which enables the pump while Start is on, turns the
      raw set point into a speed and calls the controller.
    - `src/config.st` runs `PlantProgram` as `P1` every 100 ms and the program `Screens`, which
      calls `Hmi.Display`, every 250 ms, and gives `P1`'s variables their addresses:

        | Address | Variable | What it is |
        | --- | --- | --- |
        | `%IX0.0` | `StartCmd` | the Start command |
        | `%IW2` | `SpeedRaw` | the speed set point |
        | `%QX0.0` | `HaltReq` | the halt request |

    - `libraries/hmi` is the HMI library, a package with its own `trust-lsp.toml`, which the
      project's `trust-lsp.toml` names under `[dependencies]`; `hmi/pages/overview.toml` is the
      screen.

3. Check the project and build it:

    ```bash
    trust-lsp check --project .
    ```

    ```text
    trust-lsp check: 0 error(s), 0 warning(s) in 5 file(s)
    ```

    ```bash
    trust-runtime build --project . --sources src
    ```

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 9292 bytes: code 4054, read-only data 20, starting memory 128
    ```

    The check and the build read the four files of `src` and the library's file. The build writes
    the program's image, here on an x86-64 Linux computer, and then names its memory figure, the key
    that signed it and its five sources.

4. Start the runtime in this terminal:

    ```bash
    trust-runtime run --project .
    ```

    It runs the two programs with the simulated I/O driver of `io.toml`, which leaves the inputs to
    you, and keeps running. Open a second terminal in `/tmp/trust-plant-demo/example` and read the
    pump. The first line names the scan the values come from, the runtime's time then in
    nanoseconds, its state and the quality of the values:

    ```bash
    trust-runtime ctl --project . read P1.StartCmd P1.SpeedRaw P1.Status.State P1.Status.Running P1.Status.ActualSpeed
    ```

    ```text
    scan=50 time_ns=5000209604 state=running quality=good
    P1.StartCmd : BOOL = false
    P1.SpeedRaw : INT = 0
    P1.Status.State : PumpState = "Idle"
    P1.Status.Running : BOOL = false
    P1.Status.ActualSpeed : REAL = 0.0
    ```

5. Set the speed to 1500 and switch Start on. Each write answers `"ok":true` with the status
    `queued`: the runtime writes the input at the start of the next scan.

    ```bash
    trust-runtime ctl --project . io-write %IW2 1500
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read P1.StartCmd P1.SpeedRaw P1.Status.State P1.Status.Running P1.Status.ActualSpeed
    ```

    ```text
    scan=111 time_ns=11100231475 state=running quality=good
    P1.StartCmd : BOOL = true
    P1.SpeedRaw : INT = 1500
    P1.Status.State : PumpState = "Running"
    P1.Status.Running : BOOL = true
    P1.Status.ActualSpeed : REAL = 1500.0
    ```

    The pump runs at 1500. It went through `Starting` on the way: for 1 s, ten scans, before the
    read.

6. Open the screen while the runtime runs. The runtime answers for it:

    ```bash
    curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8080/hmi
    ```

    ```text
    200
    ```

    Open <http://127.0.0.1:8080/hmi> in a browser to see the screen `hmi/pages/overview.toml`. Its
    pump symbol shows `P1.Status.Running`.

7. Switch Start off:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 false
    trust-runtime ctl --project . read P1.StartCmd P1.SpeedRaw P1.Status.State P1.Status.Running P1.Status.ActualSpeed
    ```

    ```text
    scan=172 time_ns=17200218332 state=running quality=good
    P1.StartCmd : BOOL = false
    P1.SpeedRaw : INT = 1500
    P1.Status.State : PumpState = "Idle"
    P1.Status.Running : BOOL = false
    P1.Status.ActualSpeed : REAL = 0.0
    ```

    Without Start the pump is not enabled: it is back in `Idle`, at speed 0.

8. Stop the runtime:

    ```bash
    trust-runtime ctl --project . shutdown --exit
    ```

    The runtime in the first terminal ends.

## What happened

**One project from four files and a library.** `trust-lsp.toml` names `src` as the project's
sources and the HMI library under `[dependencies]`. The check and the build read them together, so
`PlantProgram` uses the types and the function block of other files, and `Screens` the library's
`Hmi.Display`.

**The state machine.** `PumpController` keeps its state in `Status.State` from one call to the
next. Each call does what its state's branch of the `CASE` says: `Idle` moves to `Starting` and
starts the `TON` timer; `Starting` waits for the timer's `Q`, which turns TRUE once `IN` has been
TRUE for `PT`, `RampTime` here, and then moves to `Running`; `Running` sets the speed to the set
point. While the pump is not enabled, the code before the `CASE` puts it in `Idle` at speed 0 and
resets the timer, whatever its state. During `Starting` the speed grows by 0.2 a scan, then jumps to
the set point. `Fault` is declared, and `PlantProgram` asks for a halt while the pump is in it, but
no branch moves the pump to `Fault`: a place for a fault condition of your own.

**The screen.** `Screens` runs in its own task every 250 ms. After each run of that task the runtime
copies the values the screen shows, applies the operators' commands and reads the alarms, so the
screen costs nothing between scans. The page `hmi/pages/overview.toml` binds its pump symbol to
`P1.Status.Running`.

**The library.** `libraries/hmi` is a package: its own `trust-lsp.toml` names its version and its
sources. Because the project names it under `[dependencies]`, it is the project's library: its
names resolve in the project, and the check does not report its function blocks as unused.

## Try it yourself

- Slow the ramp down: set `RampTime : TIME := T#10s;` in `src/fb_pump.st`, build and run again,
  set the speed and switch Start on. A read within 10 s shows `Starting`, the speed growing by 0.2
  a scan, and the pump runs once 10 s have passed. The speed reads `3.8000007` after 19 scans, not
  `3.8`: 0.2 has no exact value in a `REAL`, and each sum keeps the error.
- In VS Code, open the project, place the cursor on `SpeedSet` in `src/program.st`, press `F2` and
  give it a new name: the rename preview lists each use. **Find All References** (`Shift+F12`) on
  `PumpState` lists its uses across the files.
- In VS Code, set a breakpoint inside the `CASE` of `src/fb_pump.st`, press `F5` and switch Start on
  in **Live Values**: the debugger stops in each state's branch in turn.

## Reference

- Specification 39: the HMI, its pages and how the runtime serves them.
- Specification 14, section 7.6: a project's sources, its libraries and its dependencies.
- `docs/public/examples/capstones.md`: this example among the capstones.
