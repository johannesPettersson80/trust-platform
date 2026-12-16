# Run & Compile

Compile your program, then run it on the simulator, both from the truST view: the **truST** icon in
the Activity Bar.

## Compile your program

Click **Compile**. It checks the whole project and builds the program. When it passes, the button shows
a check, and the status bar says so for a few seconds, for example *"Compile passed — 3 sources, no
errors."*

![The truST view after Compile: the Compile button with a check, and "Compile passed — 3 sources, no errors." in the status bar](../assets/images/vscode/vscode-run-check-passed.png)

*Compile on the shipped project `examples/memory_marker_counter`: the button shows a check, and the status
bar counts the sources it compiled.*

### When Compile fails

If the project has errors, Compile does not pass, and the button shows their number with an error icon,
for example **Compile 2**. The errors are in VS Code's **Problems** panel with their IEC references (for
example an undefined identifier on a specific line). Fix them in the editor — the Problems entries are
clickable and jump to the source.

## Choose where it runs

**Target** selects where the program runs. For a new project this is the **Simulator**, the built-in
simulator on this computer, no hardware required. **Speed ×1** below the controls is the simulation
speed, which **Change…** sets. The list shows the simulator and the runtimes you've added in
[Devices & Connections](../connect/communication-panel.md); you add or connect targets there, not from
this list. A runtime has the name it has in Devices & Connections, where each name is used once. When
two runtimes report the same name, each is followed by where it runs, for example
**Line 3 (192.168.0.10:18080)**. The project's own runtime is **This project's runtime**.

## The controller bar

Under the target, the truST view says where it runs, **on this computer** or its address, after the
name of its resource for the project's own runtime, and its state beside a dot: grey while it does not run, green while it runs, orange while it is paused, and
red when it faulted or cannot be reached. The controls below act on that target, whichever it is:

- **Connect** and **Disconnect** — for a runtime that VS Code does not start, such as one on a PLC.
  Connect checks the runtime and its token and reads its state; it attaches no debugger, so no
  breakpoint stops a machine. The other controls wait for it.
- **Start**, **Stop** and **Restart** — Restart offers a **Warm restart**, which keeps the RETAIN
  variables, and a **Cold restart**, which gives every variable its initial value.
- **Download** — while the program is stopped, builds the saved project and installs it on the
  runtime; the program stays stopped until you Start it.
- **Online Change** — changes the running program between two cycles, without a stop. A runtime on a
  computer also installs the changed program, so it keeps running after a Stop and Start or a restart
  of the runtime; the message names the installed program, as a Download's does. A chip keeps the
  change until the program stops, and Start then runs the installed program, so Download the project
  there to keep it. On the simulator it updates the running simulation.
- **Compile** and **Debug** — Debug runs the program with breakpoints and stepping, and **End Debug**
  ends the session; see [Debugging In VS Code](debugging-in-vscode.md).

A control that cannot act now is greyed out: hover it to see why, for example *"Connect to the target
first."* On a runtime, Stop, Restart, Download and Online Change name the target and ask first. The
line under the controls says what to do next. The status bar names the target and its state the same
way, for example `truST: Line 3 running`.

## Run on the simulator

Click **Start**. truST runs the program on the simulator in a debug session:

- the status bar says `truST: Simulator running`, beside the session's name;
- VS Code's debug toolbar appears at the top, with pause, the step buttons, restart and stop;
- the Run and Debug view lists the program's tasks as running;
- **Live Values** opens on the program's inputs, outputs and memory, updated every scan.

![The simulator running: the debug toolbar, the tasks Cycle and ScreenTask running, and Live Values with P1.Counter counting](../assets/images/vscode/vscode-run-simulator-running.png)

*Start on `examples/memory_marker_counter`: its tasks run, and Live Values shows `P1.Counter` and
`P1.CounterLatched` counting with the scan.*

- **Stop** — the bar's Stop, or the debug toolbar's stop button, ends the simulation.
- **Online Change** — when you've saved a change while the simulator runs, loads it without a restart.

If a start fails, the simulator stays stopped, its dot turns red, and the line under the controls says
why until the next Start.

In [Live Values](live-values.md) you watch and drive the I/O while it runs; set a breakpoint and use
[Debugging In VS Code](debugging-in-vscode.md) to step through the logic.

## Related

- [Debugging In VS Code](debugging-in-vscode.md)
- [Live Values: write, force, release](live-values.md)
- [Build, Validate, Test](build-validate-test.md)
- [Runtime UI And Control](runtime-ui-and-control.md)
