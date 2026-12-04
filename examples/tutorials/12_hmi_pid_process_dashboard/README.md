# Tutorial 12: A tank transfer with setpoints, alarms and a live screen

Run a transfer from a feed tank to a product tank without hardware: start its pump from the command
line, open the bypass, raise a pressure spike and stop it, while a screen in your browser shows the
flows, the pressures and the alarms. You learn how a program models a process scan by scan, how it
compares measurements with setpoints and limits, and how a screen shows its variables.

## What you learn

- A program can model a process one scan at a time: each scan of `P1`, every 100 ms, moves the
  valve one step towards its target, and the flows, the levels and the pressure follow from the
  valve's position.
- A setpoint is the value a measurement should have, a deviation is the measurement minus its
  setpoint, and an alarm compares a measurement with a limit. When several alarms are on, one
  message names the first of them in the order the program checks them.
- Commands come in as inputs and states go out as outputs: `VAR_CONFIG` binds them to `%IX0.0` to
  `%IX0.3` and `%QX0.0` to `%QX0.4`. The simulated driver keeps an input at the value you write, so
  a command stays on until you write it off.
- A screen shows variables by name: each object of `hmi/pages/overview.toml` binds a variable of
  `P1`, and the runtime serves the screen at `/hmi`. The pump P-1 and the valves FV-1 and XV-2 carry
  the tags a piping and instrumentation diagram (P&ID) gives them, which gives the folder its name.

## What you need

- This repository, whose `examples/tutorials/12_hmi_pid_process_dashboard` you copy, and
  `trust-runtime` and `trust-lsp`, from the truST extension for VS Code or a release archive, on
  the `PATH`.
- The truST toolchain, which compiles the program in step 3: the extension installs it on its first
  build, and beside the tools of a release archive `trust-runtime toolchain install` installs it
  once.
- No hardware. Linux or macOS, whose shell runs the commands below, two terminals, and a browser on
  the same computer. About 20 minutes.

## Step by step

1. From the root of the repository, copy the tutorial into a folder of its own:

    ```bash
    rm -rf /tmp/trust-tutorial-12
    mkdir /tmp/trust-tutorial-12
    cp -R examples/tutorials/12_hmi_pid_process_dashboard /tmp/trust-tutorial-12/project
    cd /tmp/trust-tutorial-12/project
    ```

2. Read the project's files:

    - `src/main.st` declares the program `ProcessPid`. Its first lines latch the pump: Start turns
      it on, Stop turns it off, and Stop wins while both are on:

        ```st
        IF StopCmd THEN
            PumpRunning := FALSE;
        ELSIF StartCmd THEN
            PumpRunning := TRUE;
        END_IF;
        ```

      Then it moves the valve `ValvePosition`: up 2 % per scan to 100 % while the pump runs, to
      68 % while the bypass is open, and down 4 % per scan once the pump stops. The flows follow
      the valve: the main line carries 1.45 m³/h per percent of valve, and the open bypass
      0.55 m³/h more. While the pump runs, each scan takes 0.0018 % from the feed tank and adds
      0.0015 % to the product tank per m³/h of flow; while it is stopped, the feed tank refills by
      0.08 % and the product tank drains by 0.03 % per scan. The pressure is 1.4 bar plus 0.036 bar
      per percent of valve, 0.9 bar less with the bypass open, and the spike command adds 3.8 bar.

      The setpoints depend on the mode: 128 m³/h and 4.6 bar in normal mode, 92 m³/h and 3.6 bar
      with the bypass, 0 m³/h and 1.5 bar when stopped. Three alarms compare measurements with
      limits:

        ```st
        HighPressureAlarm := PressureBar >= (PressureSetpointBar + REAL#1.5);
        LowFeedAlarm := FeedLevelPct <= (FeedLevelSetpointPct - REAL#35.0);
        HighProductAlarm := ProductLevelPct >= (ProductLevelSetpointPct + REAL#35.0);
        ```

      With the level setpoints 60 % and 55 %, the feed alarm is on at 25 % or less, and the product
      alarm at 90 % or more. `AlarmMessage` names the first alarm that is on, in this order: PT-001's
      pressure, LT-001's feed level, LT-002's product level.

    - `src/config.st` runs `P1`, the instance of `ProcessPid`, in the task `Fast` every 100 ms, and
      the program `Screens`, which calls the HMI library's `Hmi.Display`, every 250 ms. Its
      `VAR_CONFIG` binds the commands and the states:

        | Input | Command | Output | State |
        | --- | --- | --- | --- |
        | `%IX0.0` | `StartCmd` | `%QX0.0` | `PumpRunning` |
        | `%IX0.1` | `StopCmd` | `%QX0.1` | `HighPressureAlarm` |
        | `%IX0.2` | `PressureSpikeCmd` | `%QX0.2` | `LowFeedAlarm` |
        | `%IX0.3` | `BypassCmd` | `%QX0.3` | `HighProductAlarm` |
        | | | `%QX0.4` | `BypassOpen` |

    - `io.toml` chooses the `simulated` driver: no hardware, and an input keeps the value you write.
    - `runtime.toml` runs a cycle every 100 ms and serves the web interface at `127.0.0.1:18082`
      with `auth = "local"`, so a browser on this computer opens it without logging in.
    - `hmi/screen.toml` and `hmi/pages/overview.toml` are the screen: the two tank levels as bars,
      the flow and the pressure beside their setpoints, the pump and the two valves, the three
      alarms, the message and a trend of the pressure. `trust-lsp.toml` names the HMI library in
      `libraries/hmi` as a dependency.

3. Build the program:

    ```bash
    trust-runtime build --project . --sources src
    ```

    It writes `program.tpi` and an install image, reports their sizes, names the key that signed
    them and lists the sources it compiled, the HMI library's among them:

    ```text
    Sources: 3 file(s)
     - /tmp/trust-tutorial-12/project/libraries/hmi/src/hmi.st
     - /tmp/trust-tutorial-12/project/src/config.st
     - /tmp/trust-tutorial-12/project/src/main.st
    ```

4. In a second terminal, in the same folder, run it:

    ```bash
    trust-runtime run --project .
    ```

    The runtime prints its events, one JSON line each, and runs until step 11 ends it.

5. Back in the first terminal, check that it runs, and read the transfer's state:

    ```bash
    trust-runtime ctl --project . status
    trust-runtime ctl --project . read P1.ModeText P1.AlarmMessage P1.PumpRunning P1.FeedLevelPct P1.ProductLevelPct
    ```

    ```text
    state=running fault=none rt_profile=disabled rt_active=false
    scan=32 time_ns=3200171323 state=running quality=good
    P1.ModeText : STRING[80] = "STOPPED"
    P1.AlarmMessage : STRING[96] = "STOPPED: WAITING FOR START"
    P1.PumpRunning : BOOL = false
    P1.FeedLevelPct : REAL = 74.64006
    P1.ProductLevelPct : REAL = 21.009977
    ```

    Your scan and levels differ: while the pump is stopped, the feed tank fills from 72 % and the
    product tank drains from 22 %. Open <http://127.0.0.1:18082/hmi>. The screen **Tank transfer**
    shows STOPPED, the pump P-1 Stopped, the valve FV-1 at 0 % and the bypass valve XV-2 Closed.

6. Start the transfer, and after five seconds read the valve, the flow and the pressure:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read P1.ModeText P1.ValvePosition P1.TotalFlowM3h P1.FlowSetpointM3h P1.FlowDeviationM3h P1.PressureBar P1.PressureSetpointBar P1.PressureDeviationBar
    ```

    ```text
    {"audit_id":"audit-1796182343677-8-6cb476f4","id":1,"ok":true,"result":{"status":"queued"}}
    scan=238 time_ns=23800169193 state=running quality=good
    P1.ModeText : STRING[80] = "RUNNING: NORMAL MODE"
    P1.ValvePosition : REAL = 100.0
    P1.TotalFlowM3h : REAL = 145.0
    P1.FlowSetpointM3h : REAL = 128.0
    P1.FlowDeviationM3h : REAL = 17.0
    P1.PressureBar : REAL = 5.0
    P1.PressureSetpointBar : REAL = 4.6
    P1.PressureDeviationBar : REAL = 0.4000001
    ```

    The write is queued and lands at the next scan. The valve then opens 2 % per scan and is fully
    open after 50 scans, 5 s. The flow is 100 × 1.45 = 145 m³/h, 17 m³/h above its setpoint, and
    the pressure 1.4 + 100 × 0.036 = 5.0 bar, 0.4 bar above its setpoint: a `REAL` holds about
    seven significant digits, so the difference prints as `0.4000001`.

7. Watch the tanks. Read their levels and the alarms every few seconds:

    ```bash
    trust-runtime ctl --project . read P1.FeedLevelPct P1.ProductLevelPct P1.LowFeedAlarm P1.HighProductAlarm P1.AlarmActiveCount P1.AlarmMessage
    ```

    At 145 m³/h the feed tank falls by 145 × 0.0018 = 0.261 % and the product tank rises by
    145 × 0.0015 = 0.2175 % per scan. The feed alarm comes on once the feed tank is at 25 % or less,
    and the product alarm once the product tank is at 90 % or more. Within a minute of the start the
    feed tank is empty and the product tank full:

    ```text
    scan=885 time_ns=88500417131 state=running quality=good
    P1.FeedLevelPct : REAL = 0.0
    P1.ProductLevelPct : REAL = 100.0
    P1.LowFeedAlarm : BOOL = true
    P1.HighProductAlarm : BOOL = true
    P1.AlarmActiveCount : INT = 2
    P1.AlarmMessage : STRING[96] = "ALARM: LT-001 LOW FEED LEVEL"
    ```

    Two alarms are on, and the message names LT-001, the first of them in the program's order. The
    model goes on filling the product tank from an empty feed tank: it is a tutorial's model, not
    a mass balance.

8. Open the bypass:

    ```bash
    trust-runtime ctl --project . io-write %IX0.3 true
    trust-runtime ctl --project . read P1.ModeText P1.BypassOpen P1.ValvePosition P1.MainFlowM3h P1.BypassFlowM3h P1.TotalFlowM3h P1.FlowSetpointM3h P1.FlowDeviationM3h P1.PressureBar P1.PressureSetpointBar
    ```

    ```text
    scan=950 time_ns=95000181617 state=running quality=good
    P1.ModeText : STRING[80] = "RUNNING: BYPASS MODE"
    P1.BypassOpen : BOOL = true
    P1.ValvePosition : REAL = 68.0
    P1.MainFlowM3h : REAL = 98.600006
    P1.BypassFlowM3h : REAL = 37.4
    P1.TotalFlowM3h : REAL = 136.0
    P1.FlowSetpointM3h : REAL = 92.0
    P1.FlowDeviationM3h : REAL = 44.0
    P1.PressureBar : REAL = 2.948
    P1.PressureSetpointBar : REAL = 3.6
    ```

    The valve went down 3 % per scan to 67 % and back up 1 % to 68 %, where it stays. The main line
    carries 68 × 1.45 = 98.6 m³/h, which the `REAL` prints as `98.600006`, the bypass
    68 × 0.55 = 37.4 m³/h more, and the total of 136 m³/h is 44 m³/h above the bypass mode's
    setpoint. The pressure is 1.4 + 68 × 0.036 − 0.9 = 2.948 bar. On the screen XV-2 shows Open and
    FV-1 68 %.

9. Raise a pressure spike, then take it away:

    ```bash
    trust-runtime ctl --project . io-write %IX0.2 true
    trust-runtime ctl --project . read P1.PressureBar P1.HighPressureAlarm P1.AlarmActiveCount P1.AlarmMessage
    ```

    ```text
    scan=961 time_ns=96100172380 state=running quality=good
    P1.PressureBar : REAL = 6.748
    P1.HighPressureAlarm : BOOL = true
    P1.AlarmActiveCount : INT = 3
    P1.AlarmMessage : STRING[96] = "ALARM: PT-001 HIGH PRESSURE"
    ```

    2.948 + 3.8 = 6.748 bar has reached the limit 3.6 + 1.5 = 5.1 bar. Three alarms are on now, and
    the message names PT-001, the first in the order. The screen's trend shows the step.

    ```bash
    trust-runtime ctl --project . io-write %IX0.2 false
    trust-runtime ctl --project . read P1.PressureBar P1.HighPressureAlarm P1.AlarmActiveCount P1.AlarmMessage
    ```

    ```text
    scan=1007 time_ns=100700166164 state=running quality=good
    P1.PressureBar : REAL = 2.948
    P1.HighPressureAlarm : BOOL = false
    P1.AlarmActiveCount : INT = 2
    P1.AlarmMessage : STRING[96] = "ALARM: LT-001 LOW FEED LEVEL"
    ```

    The alarm follows the pressure: it keeps no state, and nothing has to acknowledge it.

10. Stop the transfer:

    ```bash
    trust-runtime ctl --project . io-write %IX0.1 true
    trust-runtime ctl --project . read P1.PumpRunning P1.BypassOpen P1.ModeText P1.ValvePosition P1.AlarmMessage
    ```

    ```text
    scan=1018 time_ns=101800181934 state=running quality=good
    P1.PumpRunning : BOOL = false
    P1.BypassOpen : BOOL = false
    P1.ModeText : STRING[80] = "STOPPED"
    P1.ValvePosition : REAL = 28.0
    P1.AlarmMessage : STRING[96] = "ALARM: LT-001 LOW FEED LEVEL"
    ```

    The pump stops and the bypass closes at once; the valve closes 4 % per scan. The alarms stay
    on until the tanks are back within their limits: the feed tank refills by 0.08 % per scan, so
    it passes 25 % after 313 scans, and the product tank drains by 0.03 % per scan, so it falls
    below 90 % after 334 scans. About 35 seconds after the stop, read again:

    ```bash
    trust-runtime ctl --project . read P1.FeedLevelPct P1.ProductLevelPct P1.LowFeedAlarm P1.HighProductAlarm P1.AlarmActiveCount P1.AlarmMessage
    ```

    ```text
    scan=1501 time_ns=150100436974 state=running quality=good
    P1.FeedLevelPct : REAL = 39.440144
    P1.ProductLevelPct : REAL = 85.2106
    P1.LowFeedAlarm : BOOL = false
    P1.HighProductAlarm : BOOL = false
    P1.AlarmActiveCount : INT = 0
    P1.AlarmMessage : STRING[96] = "STOPPED: WAITING FOR START"
    ```

    Your levels differ with the time you waited. Read the process image:

    ```bash
    trust-runtime ctl --project . io-read
    ```

    Its snapshot holds the inputs as you wrote them, `%IX0.0`, `%IX0.1` and `%IX0.3` at
    `Bool(true)` and `%IX0.2` at `Bool(false)`, and the outputs as the last scan left them, all five
    at `Bool(false)`.

11. End the runtime:

    ```bash
    trust-runtime ctl --project . shutdown --exit
    ```

    The runtime in the second terminal ends.

## What happened

**The scan.** Every 100 ms the runtime copied the input image into `P1`'s commands, ran `P1` once,
and copied its states out to the output image. A write to an input is queued and lands at the next
scan. Nothing in `ProcessPid` reads a clock: the valve moves a fixed step per scan, so its 5 s from
0 % to 100 % are 50 scans of 100 ms.

**The model.** Per scan, with the valve position `v` in percent and the total flow `Q` in m³/h:

```text
Q = 1.45 × v, plus 0.55 × v while the bypass is open
pump running:  feed level −= 0.0018 × Q,  product level += 0.0015 × Q
pump stopped:  feed level += 0.08,        product level −= 0.03
pressure = 1.4 + 0.036 × v, minus 0.9 while the bypass is open, plus 3.8 during a spike
```

The pressure is `1.1 + 0.004 × v` while the pump is stopped, and each level is held between 0 %
and 100 %. The numbers are a model's, chosen so that each scenario shows within a minute, not those
of a real plant.

**Setpoints, deviations and alarms.** A setpoint says what a measurement should be, and the
deviation, the measurement minus the setpoint, how far it is off: +17 m³/h in step 6, +44 m³/h in
step 8. Here nothing acts on the deviation. A controller would move the valve to bring it to zero,
as the PID loops of the control course (`examples/control`) do. An alarm is on while its
measurement has reached its limit and off as soon as it has not: these alarms keep no state, so the
pressure alarm went off with the spike, and the level alarms went off when the levels came back.
The count tells how many are on, and the message names the first in the program's order.

**Commands that stay on.** The simulated driver keeps each input at what you wrote, so `StartCmd`
stayed TRUE after step 6, and `StopCmd` stays TRUE after step 10. The latch
`IF StopCmd ... ELSIF StartCmd` makes Stop win while both are on; a push button would send a short
pulse instead.

**The screen.** The program `Screens` calls `Hmi.Display` every 250 ms; after its task the runtime
copies the values that the screen shows. Each object of `hmi/pages/overview.toml` names its
variable, such as `value = "P1.FeedLevelPct"` for the feed tank's bar.

## Try it yourself

- Release Stop: `trust-runtime ctl --project . io-write %IX0.1 false`. `StartCmd` is still TRUE,
  so the pump starts again at once, in bypass mode, since `BypassCmd` is still TRUE too. To start
  and stop like a push button, write a command TRUE and then FALSE: the latch holds the pump's
  state.
- With the pump running again, close the bypass with `io-write %IX0.3 false`, wait until the valve
  is fully open, and write `%IX0.2` TRUE: the pressure reaches 5.0 + 3.8 = 8.8 bar against the
  limit 4.6 + 1.5 = 6.1 bar.
- Add a low-flow alarm. In `src/main.st`, declare `LowFlowAlarm : BOOL := FALSE;`, set it with
  `LowFlowAlarm := PumpRunning AND TotalFlowM3h < REAL#50.0;`, and bind it with
  `P1.LowFlowAlarm AT %QX0.5 : BOOL;` in `VAR_CONFIG`. Build and run again: after a start it is on
  for 17 scans, until the valve has passed 50 / 1.45 = 34.5 %.

## Reference

- `src/main.st`: the program `ProcessPid`, with its model, setpoints and alarms.
- `src/config.st`: the configuration `TutorialPidProcess`, with the tasks `Fast` (100 ms) and
  `ScreenTask` (250 ms), the program instance `P1` and `VAR_CONFIG`.
- `io.toml`: the `simulated` driver.
- `runtime.toml`: the resource's cycle of 100 ms, control in `production` mode, and the web
  interface at `127.0.0.1:18082` with local access.
- `hmi/`: the screen **Tank transfer** and its page `overview.toml`; `libraries/hmi`: the HMI
  library, copied so that the tutorial stands on its own.

| Address | Variable | Type | Direction |
| --- | --- | --- | --- |
| `%IX0.0` | `P1.StartCmd` | `BOOL` | input, start the pump |
| `%IX0.1` | `P1.StopCmd` | `BOOL` | input, stop the pump; wins over Start |
| `%IX0.2` | `P1.PressureSpikeCmd` | `BOOL` | input, add 3.8 bar |
| `%IX0.3` | `P1.BypassCmd` | `BOOL` | input, open the bypass while the pump runs |
| `%QX0.0` | `P1.PumpRunning` | `BOOL` | output, the pump runs |
| `%QX0.1` | `P1.HighPressureAlarm` | `BOOL` | output, pressure ≥ setpoint + 1.5 bar |
| `%QX0.2` | `P1.LowFeedAlarm` | `BOOL` | output, feed level ≤ 25 % |
| `%QX0.3` | `P1.HighProductAlarm` | `BOOL` | output, product level ≥ 90 % |
| `%QX0.4` | `P1.BypassOpen` | `BOOL` | output, the bypass is open |

- Specification 11: the process image, `io-write` and `variables.read`, which `ctl read` sends.
- Specification 39: the screen, its page files and the HMI library's `Hmi.Display`.
- Tutorial 09 for a safe state at a stop, and tutorial 17 for other I/O drivers.
