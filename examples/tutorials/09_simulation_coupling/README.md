# Tutorial 09: Simulation Coupling

Couple a program to simulated I/O and run it without hardware: write a tank level to the input
`%IW0`, watch the high-level alarm at the output `%QX0.0` follow it, and stop the program to see
the output take its safe value. You learn how a configuration binds variables to addresses and
what the simulated I/O driver and `simulation.toml` do.

## What you learn

- A configuration binds a program's variables to addresses: `VAR_CONFIG` puts `TankLevelRaw` at
  the input word `%IW0` and `HighLevelAlarm` at the output bit `%QX0.0`. Before each scan the
  runtime copies the inputs into the program's variables, and after it the outputs out of them.
- The `simulated` driver of `io.toml` touches no hardware: an input keeps the value you write
  until you write another, and `[[io.safe_state]]` names the value an output takes when the
  program stops.
- `simulation.toml` makes the run a simulation, which the runtime reports as such. Tutorial 18
  adds what a simulation can hold besides: couplings between signals, disturbances and faults.

## What you need

- This repository, whose `examples/tutorials/09_simulation_coupling` you copy, and
  `trust-runtime` and `trust-lsp`, from the truST extension for VS Code or a release archive, on
  the `PATH`.
- The truST toolchain, which compiles the program in step 3: the extension installs it on its first
  build, and beside the tools of a release archive `trust-runtime toolchain install` installs it
  once.
- No hardware. Linux or macOS, whose shell runs the commands below, and two terminals. About 15
  minutes.

## Step by step

1. From the root of the repository, copy the tutorial into a folder of its own:

    ```bash
    rm -rf /tmp/trust-tutorial-09
    mkdir /tmp/trust-tutorial-09
    cp -R examples/tutorials/09_simulation_coupling /tmp/trust-tutorial-09/project
    cd /tmp/trust-tutorial-09/project
    ```

2. Read the project's files:

    - `src/main.st` declares the program `SimulationCouplingDemo`. Each scan it compares the raw
      level with 500:

        ```st
        HighLevelAlarm := WORD_TO_UINT(TankLevelRaw) >= 500;
        ```

      A raw input word is a bit string; `WORD_TO_UINT` reads its 16 bits as the unsigned number
      they stand for, 0 to 65535.
    - The same file's `CONFIGURATION` runs the program as `P1` every 100 ms and binds its two
      variables:

        | Address | Variable | What it is |
        | --- | --- | --- |
        | `%IW0` | `P1.TankLevelRaw` | the tank's level, as a raw word |
        | `%QX0.0` | `P1.HighLevelAlarm` | the high-level alarm |

    - `io.toml` chooses the `simulated` driver and gives `%QX0.0` the safe value `FALSE`.
    - `simulation.toml` turns the simulation on with `enabled = true`, at the pace of the clock on
      the wall, `time_scale = 1`, and fixes the seed of its random draws, `seed = 42`, so that a
      run can be repeated exactly; this project draws none.

3. Check the project and build it:

    ```bash
    trust-lsp check --project .
    ```

    ```text
    trust-lsp check: 0 error(s), 0 warning(s) in 1 file(s)
    ```

    ```bash
    trust-runtime build --project . --sources src
    ```

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 2140 bytes: code 713, read-only data 0, starting memory 4
    ```

    The build writes the program's image, here on an x86-64 Linux computer, and then names its
    memory figure, the key that signed it and its source.

4. Start the runtime in this terminal:

    ```bash
    trust-runtime run --project .
    ```

    It runs the program with the simulated driver and keeps running. Open a second terminal in
    `/tmp/trust-tutorial-09/project` and ask for the runtime's settings:

    ```bash
    trust-runtime ctl --project . config-get
    ```

    Among them, `"simulation.enabled":true`, `"simulation.mode":"simulation"` and
    `"simulation.warning":"Simulation mode active (time scale x1). Not for live hardware."`:
    `simulation.toml` made the run a simulation.

5. Read the level and the alarm. The first line names the scan the values come from, the
   runtime's time then in nanoseconds, its state and the quality of the values. In a simulation the
   time is the simulation's: it moves by exactly one cycle, 100 ms, at each scan, so it reads the
   scan number times 100,000,000.

    ```bash
    trust-runtime ctl --project . read P1.TankLevelRaw P1.HighLevelAlarm
    ```

    ```text
    scan=70 time_ns=7000000000 state=running quality=good
    P1.TankLevelRaw : WORD = 0
    P1.HighLevelAlarm : BOOL = false
    ```

6. Write a level of 300. The write answers `"ok":true` with the status `queued`: the runtime writes
   the input at the start of the next scan.

    ```bash
    trust-runtime ctl --project . io-write %IW0 300
    trust-runtime ctl --project . read P1.TankLevelRaw P1.HighLevelAlarm
    ```

    ```text
    scan=111 time_ns=11100000000 state=running quality=good
    P1.TankLevelRaw : WORD = 300
    P1.HighLevelAlarm : BOOL = false
    ```

7. Write the two levels on either side of the limit. First 499:

    ```bash
    trust-runtime ctl --project . io-write %IW0 499
    trust-runtime ctl --project . read P1.TankLevelRaw P1.HighLevelAlarm
    ```

    ```text
    scan=152 time_ns=15200000000 state=running quality=good
    P1.TankLevelRaw : WORD = 499
    P1.HighLevelAlarm : BOOL = false
    ```

    The alarm stays off. Then 500:

    ```bash
    trust-runtime ctl --project . io-write %IW0 500
    trust-runtime ctl --project . read P1.TankLevelRaw P1.HighLevelAlarm
    ```

    ```text
    scan=193 time_ns=19300000000 state=running quality=good
    P1.TankLevelRaw : WORD = 500
    P1.HighLevelAlarm : BOOL = true
    ```

    The alarm is on.

8. Stop the program while the alarm is on. The runtime keeps running, in the Stopped state:

    ```bash
    trust-runtime ctl --project . shutdown
    trust-runtime ctl --project . status
    ```

    ```text
    state=stopped fault=none rt_profile=disabled rt_active=false
    ```

    Read the level and the alarm again:

    ```bash
    trust-runtime ctl --project . read P1.TankLevelRaw P1.HighLevelAlarm
    ```

    ```text
    scan=214 time_ns=21400000000 state=stopped quality=stale
    P1.TankLevelRaw : WORD = 500
    P1.HighLevelAlarm : BOOL = true
    ```

    The variable keeps the value of the last scan, and the read marks it `stale`. The output is
    another matter. Read the process image:

    ```bash
    trust-runtime ctl --project . io-read
    ```

    Its snapshot holds `%IW0` at `Word(500)` and `%QX0.0` at `Bool(false)`, and is marked
    `"safe_state":true`: the stop drove the output to the safe value of `io.toml`. The first
    terminal logs it as the event `runtime_safe_state_applied`, with
    `"outputs":[{"address":"%QX0.0","value":"Bool(false)"}]`.

9. End the runtime:

    ```bash
    trust-runtime ctl --project . shutdown --exit
    ```

    The runtime in the first terminal ends.

## What happened

**An alarm limit.** A limit alarm compares a measured value with a fixed limit and is on while the
value has reached the limit. Here the measured value is the raw level at `%IW0`, and the limit is
500:

```text
HighLevelAlarm = (L >= 500)
```

where `L` is `WORD_TO_UINT(TankLevelRaw)`, the level as a number from 0 to 65535, and
`HighLevelAlarm` is TRUE or FALSE. At 499, `499 >= 500` is false and the alarm is off; at 500,
`500 >= 500` is true and it is on. The comparison has no dead band, so a level that wavers around
500 would switch the alarm on and off from one scan to the next.

**The scan.** A write to `%IW0` does not reach the program at once: the runtime queues it, writes
it into the input image at the start of the next scan, and copies the image into `TankLevelRaw`.
The program then sets `HighLevelAlarm`, and at the end of the scan the runtime copies it out to
`%QX0.0`. So the alarm follows a write at the next scan, which starts at most one cycle, 100 ms,
after it.

**The simulated driver and the simulation.** The `simulated` driver of `io.toml` reads and writes
no hardware: the input image keeps what you write, and only another write or a force changes it. `simulation.toml`
makes the run a simulation, which the runtime reports in its settings and refuses to combine with
a physical I/O driver. A simulation keeps its own time: it starts at 0 at the first scan and moves
by exactly one cycle at each scan, never by the clock on the wall, and `time_scale = 1` paces the
scans at the wall clock's speed. At scan 193 of step 7 the time was 193 × 100 ms = 19.3 s,
`time_ns=19300000000`. This project's simulation holds nothing but that clock; the couplings,
disturbances and faults it may also hold are the subject of tutorial 18.

**The safe state.** When the program stops, the runtime writes each output that
`[[io.safe_state]]` names to its safe value, here `%QX0.0` to FALSE, whatever the last scan left
in it. The variable keeps its last value: the safe state is the output's, not the program's. Here
the safe value switches the alarm off. A fail-safe alarm is often wired the other way round, its
output on while the level is fine, so that a stopped program or a broken wire raises it too;
tutorial 19 rehearses safe states at a fault.

## Try it yourself

- Force the input: with the runtime running, `trust-runtime ctl --project . io-force %IW0 300`
  answers `"status":"forced"` and the alarm goes off. A write of 700 then changes nothing: the force
  wins at every scan, and `P1.TankLevelRaw` still reads 300. `io-unforce %IW0` releases it, and the
  input keeps 300 until the next write, since the simulated driver has no level of its own; a real
  input's next read would bring the field's value back. A write of 700 then raises the alarm.
- Add a warning below the alarm. In `src/main.st`, declare `HighLevelWarning : BOOL;` beside
  `HighLevelAlarm`, set it with `HighLevelWarning := WORD_TO_UINT(TankLevelRaw) >= 400;`, and bind
  it with `P1.HighLevelWarning AT %QX0.1 : BOOL;` in `VAR_CONFIG`. Build and run again: 350 sets
  neither, 450 sets the warning only, 550 sets both. At a stop the runtime drives only the outputs
  that `io.toml` names, so give `%QX0.1` a safe value too, as a second `[[io.safe_state]]` table.
- In VS Code, open this folder, open `src/main.st` and press **Start** in the truST view: the
  Simulator runs the program and **Live Values** opens. Write `%IW0` under **Inputs**: 300 leaves
  `%QX0.0` FALSE, and 600 sets it TRUE. A forced row must be released before it is written again.

## Reference

- `src/main.st`: the program `SimulationCouplingDemo` and its configuration: the task `Cycle`
  every 100 ms and the program instance `P1`.
- `io.toml`: the `simulated` driver and the safe state of `%QX0.0`.
- `simulation.toml`: the simulation, at the clock's pace, with the seed 42.
- `runtime.toml`: the runtime's settings: the resource's cycle of 100 ms, control in `debug`
  mode, the web interface off, and the fault policy `halt`, under which a fault leaves the outputs
  as the last scan drove them (tutorial 19 sets `safe_halt`).

| Address | Variable | Type | Direction |
| --- | --- | --- | --- |
| `%IW0` | `P1.TankLevelRaw` | `WORD` | input, the raw level |
| `%QX0.0` | `P1.HighLevelAlarm` | `BOOL` | output, on from 500 |

To adapt it, change the limit in `src/main.st`, or bind other addresses in `VAR_CONFIG`. To run the
program on real I/O, choose a driver of tutorial 17 in `io.toml` and set `enabled = false` in
`simulation.toml`: the runtime refuses a physical driver while the simulation is on.

- Specification 11: the process image, `io-write`, `io-force` and `io-unforce`, and the safe state.
- Specification 46: `simulation.toml`.
- Tutorial 17 for other I/O drivers, tutorial 18 for couplings, disturbances and faults, and
  tutorial 19 for the safe state at a fault.
