# Web UI Complete Project: a motor station in the browser

Run a motor station without hardware: press its Start, Stop and Reset buttons and trip its overload
from the command line, while the runtime's screen in your browser shows the motor, the fault and the
run hours, and its browser IDE shows the project. You learn how a start/stop circuit with a latched
fault is written, and how one runtime serves a project's program, I/O, screen and IDE together.

## What you learn

- A start/stop circuit seals the motor in: a press of Start turns it on, and it stays on until Stop.
  Stop and the fault win over Start, and only a new press starts it, so a held Start button does
  not restart the motor after a Stop.
- A latched fault stays after its cause is gone: the overload stops the motor and sets the fault,
  and a press of Reset clears it only once the overload is gone. The reset does not start the motor.
- A project's parts work together in one runtime: the program reads its push buttons at inputs and
  drives the motor's contactor and the fault lamp at outputs (`AT %IX`, `AT %QX`), `io.toml`
  chooses the driver and the outputs' safe state, and `runtime.toml` serves the screen at `/hmi` and
  the browser IDE at `/ide`.

## What you need

- This repository, whose `examples/web_ui_complete_project` you copy, and `trust-runtime` and
  `trust-lsp`, from the truST extension for VS Code or a release archive, on the `PATH`.
- The truST toolchain, which compiles the program in step 3: the extension installs it on its first
  build, and beside the tools of a release archive `trust-runtime toolchain install` installs it
  once.
- No hardware. Linux or macOS, whose shell runs the commands below, two terminals, and a browser on
  the same computer. About 15 minutes.

## Step by step

1. From the root of the repository, copy the project into a folder of its own:

    ```bash
    rm -rf /tmp/trust-motor-station
    mkdir /tmp/trust-motor-station
    cp -R examples/web_ui_complete_project /tmp/trust-motor-station/project
    cd /tmp/trust-motor-station/project
    ```

2. Read the project's files:

    - `src/main.st` declares the program `Main`. Its push buttons and the overload contact are
      inputs, and the motor's contactor and the fault lamp are outputs:

        | Address | Variable | Meaning |
        | --- | --- | --- |
        | `%IX0.0` | `StartBtn` | the Start button, TRUE while pressed |
        | `%IX0.1` | `StopBtn` | the Stop button, TRUE while pressed |
        | `%IX0.2` | `FaultReset` | the Reset button, TRUE while pressed |
        | `%IX0.3` | `Overload` | the motor protection's overload contact, TRUE while tripped |
        | `%QX0.0` | `MotorRun` | the motor's contactor |
        | `%QX0.1` | `FaultLatched` | the fault lamp |

      Each scan, `Main` runs these lines:

        ```st
        StartPressed(CLK := StartBtn);
        ResetPressed(CLK := FaultReset);

        IF Overload THEN
            FaultLatched := TRUE;
        ELSIF ResetPressed.Q THEN
            FaultLatched := FALSE;
        END_IF;

        IF StopBtn OR FaultLatched THEN
            MotorRun := FALSE;
        ELSIF StartPressed.Q THEN
            MotorRun := TRUE;
        END_IF;

        IF MotorRun THEN
            RunHours := RunHours + CycleSeconds / 3600.0;
        END_IF;
        ```

      `StartPressed` and `ResetPressed` are `R_TRIG` blocks: their output `Q` is TRUE in the one
      scan in which the button goes from FALSE to TRUE, the press. `RunHours`, an `LREAL`, adds
      the scan's 0.02 s as hours while the motor runs. The configuration `Config` runs `Main` in
      the task `MainTask` every 20 ms, and the program `Screens`, which calls the HMI library's
      `Hmi.Display`, every 250 ms.
    - `io.toml` chooses the `simulated` driver: no hardware, and an input keeps the value you
      write. Its safe state turns both outputs off when the runtime stops.
    - `runtime.toml` runs a cycle every 20 ms, with control in `debug` mode, and serves the web
      interface at `127.0.0.1:8080` with `auth = "local"`, so a browser on this computer opens it
      without logging in.
    - `hmi/screen.toml` and `hmi/pages/overview.toml` are the screen **Motor station**: the motor,
      the overload and the fault on the left, the three push buttons in the middle, and the run
      hours and the cycle time on the right. `trust-lsp.toml` names the HMI library in
      `libraries/hmi` as a dependency.
    - `simulation.toml` holds the settings of a simulation with injected faults, which tutorial 18
      uses. It is off here (`enabled = false`).

3. Build the program:

    ```bash
    trust-runtime build --project . --sources src
    ```

    It writes `program.tpi` and an install image, reports their sizes, names the key that signed
    them and lists the sources it compiled, the HMI library's among them:

    ```text
    Sources: 2 file(s)
     - /tmp/trust-motor-station/project/libraries/hmi/src/hmi.st
     - /tmp/trust-motor-station/project/src/main.st
    ```

4. In a second terminal, in the same folder, run it:

    ```bash
    trust-runtime run --project .
    ```

    The runtime prints its events, one JSON line each, and runs until step 11 ends it.

5. Back in the first terminal, check that it runs, and read the motor's state:

    ```bash
    trust-runtime ctl --project . status
    trust-runtime ctl --project . read Main.MotorRun Main.FaultLatched Main.RunHours Main.CycleSeconds
    ```

    ```text
    state=running fault=none rt_profile=disabled rt_active=false
    scan=114 time_ns=2280115480 state=running quality=good
    Main.MotorRun : BOOL = false
    Main.FaultLatched : BOOL = false
    Main.RunHours : LREAL = 0.0
    Main.CycleSeconds : LREAL = 0.02
    ```

    Your scan differs. Open <http://127.0.0.1:8080/hmi>. The screen **Motor station** shows the
    motor M1 with every lamp off, **Run hours** at 0.000 h and **Cycle time** at 0.020 s.

6. Press Start. A push button is TRUE only while it is pressed, so write its input TRUE, read, and
   write it FALSE again:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read Main.StartBtn Main.MotorRun
    trust-runtime ctl --project . io-write %IX0.0 false
    ```

    ```text
    {"audit_id":"audit-1796187224400-8-b3014eff","id":1,"ok":true,"result":{"status":"queued"}}
    scan=317 time_ns=6340163333 state=running quality=good
    Main.StartBtn : BOOL = true
    Main.MotorRun : BOOL = true
    {"audit_id":"audit-1796187224985-12-46745c60","id":1,"ok":true,"result":{"status":"queued"}}
    ```

    Each write is queued and lands at the next scan. The press started the motor, and it stays on
    after you release Start: on the screen, **Motor running** lights. Ten seconds later, read
    again:

    ```bash
    trust-runtime ctl --project . read Main.StartBtn Main.MotorRun Main.RunHours
    ```

    ```text
    scan=820 time_ns=16400166920 state=running quality=good
    Main.StartBtn : BOOL = false
    Main.MotorRun : BOOL = true
    Main.RunHours : LREAL = 0.0029444444444444305
    ```

    The motor has run 530 scans of 20 ms, 10.6 s, which is 530 × 0.02 / 3600 = 0.0029444 h. On
    the screen, **Run hours** goes up by 0.001 h every 3.6 s.

7. Trip the overload, as the motor protection does when the motor draws too much current for too
   long:

    ```bash
    trust-runtime ctl --project . io-write %IX0.3 true
    trust-runtime ctl --project . read Main.Overload Main.MotorRun Main.FaultLatched Main.RunHours
    ```

    ```text
    scan=1017 time_ns=20340136329 state=running quality=good
    Main.Overload : BOOL = true
    Main.MotorRun : BOOL = false
    Main.FaultLatched : BOOL = true
    Main.RunHours : LREAL = 0.0038888888888888693
    ```

    The overload stopped the motor and latched the fault, and the run hours stopped at 700 scans,
    0.0038889 h. On the screen, **Overload** and **Fault latched** show their red alarm mark and
    **Motor running** is off. Press Start; each write answers `queued` as in step 6:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read Main.StartBtn Main.MotorRun Main.FaultLatched
    trust-runtime ctl --project . io-write %IX0.0 false
    ```

    ```text
    scan=1214 time_ns=24280125979 state=running quality=good
    Main.StartBtn : BOOL = true
    Main.MotorRun : BOOL = false
    Main.FaultLatched : BOOL = true
    ```

    The fault wins over Start: the motor stays stopped.

8. Press Reset while the overload is still on:

    ```bash
    trust-runtime ctl --project . io-write %IX0.2 true
    trust-runtime ctl --project . read Main.FaultReset Main.Overload Main.FaultLatched
    trust-runtime ctl --project . io-write %IX0.2 false
    ```

    ```text
    scan=1243 time_ns=24860139119 state=running quality=good
    Main.FaultReset : BOOL = true
    Main.Overload : BOOL = true
    Main.FaultLatched : BOOL = true
    ```

    The reset does nothing while the overload is on. Clear the overload, as its contact does once
    the motor has cooled:

    ```bash
    trust-runtime ctl --project . io-write %IX0.3 false
    trust-runtime ctl --project . read Main.Overload Main.FaultLatched Main.MotorRun
    ```

    ```text
    scan=1273 time_ns=25460141805 state=running quality=good
    Main.Overload : BOOL = false
    Main.FaultLatched : BOOL = true
    Main.MotorRun : BOOL = false
    ```

    The fault stays latched after its cause is gone. Press Reset:

    ```bash
    trust-runtime ctl --project . io-write %IX0.2 true
    trust-runtime ctl --project . read Main.FaultReset Main.FaultLatched Main.MotorRun
    trust-runtime ctl --project . io-write %IX0.2 false
    ```

    ```text
    scan=1302 time_ns=26040148186 state=running quality=good
    Main.FaultReset : BOOL = true
    Main.FaultLatched : BOOL = false
    Main.MotorRun : BOOL = false
    ```

    The fault is cleared, **Fault latched** goes off on the screen, and the motor stays stopped:
    a reset does not start it.

9. Start the motor again, and a few seconds later press Stop:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read Main.MotorRun
    trust-runtime ctl --project . io-write %IX0.0 false
    ```

    `Main.MotorRun` reads `true`. Then:

    ```bash
    trust-runtime ctl --project . io-write %IX0.1 true
    trust-runtime ctl --project . read Main.StopBtn Main.MotorRun Main.RunHours
    trust-runtime ctl --project . io-write %IX0.1 false
    ```

    ```text
    scan=1784 time_ns=35680145675 state=running quality=good
    Main.StopBtn : BOOL = true
    Main.MotorRun : BOOL = false
    Main.RunHours : LREAL = 0.005444444444444416
    ```

    The run hours went on from the 700 scans of step 7: this run's 280 scans make 980 scans,
    0.0054444 h. Your numbers differ with the time between your commands. Read the process image:

    ```bash
    trust-runtime ctl --project . io-read
    ```

    Its snapshot names each address with its variable, `%IX0.0` `Main.StartBtn` to `%IX0.3`
    `Main.Overload`, `%QX0.0` `Main.MotorRun` and `%QX0.1` `Main.FaultLatched`, each at
    `Bool(false)`: every button is released, and the motor and the lamp are off.

10. Open <http://127.0.0.1:8080/ide>. The runtime also serves a browser IDE, whose **Files** list
    holds the project's files: `src`, `hmi`, `libraries`, `io.toml`, `runtime.toml` and the
    others. Click `src` and then `main.st`: the editor shows the program you read in step 2.

11. End the runtime:

    ```bash
    trust-runtime ctl --project . shutdown --exit
    ```

    The runtime sets both outputs to their safe state and ends. Its last event in the second
    terminal is `runtime_safe_state_applied`, with `%QX0.0` and `%QX0.1` at `Bool(false)`.

## What happened

**The scan.** Every 20 ms the runtime copied the input image into `Main`'s buttons, ran `Main`
once, and copied the contactor and the lamp out to the output image. A write to an input is queued
and lands at the next scan, and the simulated driver keeps it until you write again: that is why
each press is a write TRUE and a write FALSE.

**The press.** An `R_TRIG` block detects a rising edge, a change from FALSE to TRUE (IEC 61131-3,
the standard function block `R_TRIG`). In words: its output is TRUE in the scan in which its input
has just come on, and FALSE in every other scan, however long the input stays on. With `M` the
input of the scan before:

```text
Q = CLK AND NOT M
```

In step 6, `StartBtn` came on at one scan: `Q` was TRUE for that scan only, and the motor stayed on
in the scans after it by its own value.

**The seal-in and the latch.** A seal-in keeps an output on after the command that turned it on
has gone; a latch keeps a fault after its cause has gone. With `n` the scan, `Start↑` and `Reset↑`
the presses that the `R_TRIG` blocks detect, and `Stop` and `Overload` the inputs:

```text
FaultLatched(n) = Overload(n) OR (FaultLatched(n−1) AND NOT Reset↑(n))
MotorRun(n)     = NOT (Stop(n) OR FaultLatched(n)) AND (Start↑(n) OR MotorRun(n−1))
```

The overload sets the fault in every scan it is on, so a reset can clear it only after the overload
has gone, as in step 8. Stop and the fault appear in `MotorRun` before Start, so they win when they
come together, as in step 7.

**The run hours.** While the motor runs, each scan adds its time in hours:

```text
RunHours(n) = RunHours(n−1) + CycleSeconds / 3600
```

`CycleSeconds` is the interval of `MainTask`, 0.02 s. In step 6, 530 scans gave
530 × 0.02 / 3600 = 0.0029444 h. The `LREAL` printed `0.0029444444444444305`: 0.02 / 3600 has no
exact binary form, so the sum of 530 additions differs from the product in its last digits. A `REAL`, with about 7 digits, would not do: once the run hours pass 128 h, half the step
between two `REAL` values is larger than 0.02 / 3600 h, and the sum would stop growing.

**The screen.** The program `Screens` calls `Hmi.Display` every 250 ms; after its task, the
runtime copies the values that the screen shows. Each object of `hmi/pages/overview.toml` names its
variable, such as `state = "Main.MotorRun"` for **Motor running**. The objects **Overload** and
**Fault latched** have `variant = "alarm"`, which shows the red mark while the variable is TRUE.

**The safe state.** When the runtime stops, it writes each output that `io.toml` lists to its safe
value, so the motor and the lamp went off with step 11.

## Try it yourself

- Hold Start and press Stop: write `%IX0.0` TRUE, then `%IX0.1` TRUE. The motor starts on the
  press of Start and stops with Stop, which wins. Release Stop with `io-write %IX0.1 false`: the
  motor stays stopped although Start is still held, because only a new press starts it. Release
  Start with `io-write %IX0.0 false`.
- Hold Reset while the overload clears: write `%IX0.3` TRUE, `%IX0.2` TRUE, then `%IX0.3` FALSE.
  `Main.FaultLatched` stays TRUE, because the press of Reset came while the overload was on. Write
  `%IX0.2` FALSE and press Reset again: the fault clears.
- Make Stop fail-safe. On a machine, the Stop button is wired normally closed, its input TRUE while
  the button is not pressed, so that a broken wire stops the motor as a press does. In
  `src/main.st`, change `IF StopBtn OR FaultLatched THEN` to `IF NOT StopBtn OR FaultLatched THEN`,
  build, run and press Start: the motor does not start. Write `%IX0.1` TRUE, as the closed circuit
  holds it, and press Start again: now it runs, and writing `%IX0.1` FALSE stops it.

## Reference

- `src/main.st`: the program `Main` with its push buttons, its seal-in, its latch and its run hours;
  the program `Screens`; the configuration `Config` with the tasks `MainTask` (20 ms) and
  `ScreenTask` (250 ms).
- `io.toml`: the `simulated` driver and the safe state of the two outputs.
- `runtime.toml`: the resource `Cpu` with its cycle of 20 ms, control in `debug` mode, and the web
  interface at `127.0.0.1:8080` with local access, which serves `/hmi` and `/ide`.
- `hmi/`: the screen **Motor station** and its page `overview.toml`; `libraries/hmi`: the HMI
  library, copied so that the project stands on its own.
- `simulation.toml`: the simulation settings of tutorial 18, off.

| Address | Variable | Type | Direction |
| --- | --- | --- | --- |
| `%IX0.0` | `Main.StartBtn` | `BOOL` | input, the Start button; a press starts the motor |
| `%IX0.1` | `Main.StopBtn` | `BOOL` | input, the Stop button; wins over Start |
| `%IX0.2` | `Main.FaultReset` | `BOOL` | input, the Reset button; clears the fault once the overload is gone |
| `%IX0.3` | `Main.Overload` | `BOOL` | input, the overload contact; stops the motor and latches the fault |
| `%QX0.0` | `Main.MotorRun` | `BOOL` | output, the motor's contactor; safe state FALSE |
| `%QX0.1` | `Main.FaultLatched` | `BOOL` | output, the fault lamp; safe state FALSE |

To adapt the project to a machine, choose its I/O driver in `io.toml` (tutorial 17) and wire Stop
and the overload contact normally closed, as the last change above does for Stop. To keep the run
hours over a restart, declare `RunHours` in a `VAR RETAIN` section and choose a retain mode in
`runtime.toml` (the guide "Retain Across Restarts", `examples/retain_counter`). If you change the
interval of `MainTask`, change `CycleSeconds` with it.

- Specification 11: the process image, `io-write`, `io-read` and `variables.read`, which `ctl read`
  sends, and the safe state.
- Specification 39: the screen, its page files and the HMI library's `Hmi.Display`.
- IEC 61131-3: the standard function block `R_TRIG`.
