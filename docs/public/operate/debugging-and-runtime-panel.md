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
simulator on this computer, no hardware required. The list shows the simulator, the project's own
runtime and the runtimes you've added in [Devices & Connections](../connect/communication-panel.md);
you add or connect targets there, not from this list. A project can have several runtimes, so each
one has its own name: the name you gave it in Devices & Connections (**Runtime name (optional)** in
**Connect existing runtime**, kept for this workspace), else the name it has there, where each name is
used once, and for the project's own runtime otherwise the resource name of its `runtime.toml`, else
its folder's name.
When two runtimes have the same name, each is followed by where it runs, for example
**Line 3 (192.168.0.10:18080)**. Hover the Target to see where the selected one runs.

## The controller bar

The controller bar acts on the selected target, whichever it is, and looks like VS Code's own debug
toolbar:

- **Connect** and **Disconnect** — the plug button to the right of the Target, for a runtime that VS
  Code does not start, such as one on a PLC. Connect checks the runtime and its token and reads its
  state; it attaches no debugger, so no breakpoint stops a machine. The other controls wait for it.
  The simulator needs no connection, so its Target has no plug button.
- The status line under the Target: a dot and the state. For a runtime that VS Code does not start
  it says **Disconnected** with a grey dot until you connect, then for example
  **Connected · Running**, or **Connected · Empty** while no program is installed, with a green dot
  while VS Code is connected and a red one when the program faulted or the runtime cannot be
  reached. For the simulator the dot is grey while the program does not run, green while it runs,
  orange while it is paused and red when it faulted.
  **Debugger attached** at its end says that a debug session is attached, and **Breakpoint** that a
  breakpoint holds the program.
- The toolbar, from left to right:
  - **Compile** checks and builds the project (see above).
  - **Start** and **Stop** share one place: Start while the program does not run, Stop while it runs.
  - **Debug** attaches to the selected external controller. **End Debug** keeps it
    connected. The Simulator already runs under the debugger. See [Debugging In VS Code](debugging-in-vscode.md).
  - **Download** and **Online Change** share the labelled place at the right. While the program is
    stopped, **Download** builds the saved project and installs it on the runtime; the program stays
    stopped until you Start it. While it runs, **Online Change** changes the running program between
    two cycles, without a stop. A runtime on a computer also installs the changed program, so it
    keeps running after a Stop and Start or a restart of the runtime; the message names the installed
    program, as a Download's does. A chip keeps the change until the program stops, and Start then
    runs the installed program, so Download the project there to keep it. On the simulator it updates
    the running simulation.
- **Warm Restart** and **Cold Restart** — in the side panel's **More Actions** menu (**…** in its
  title). Both start the program again: a warm restart keeps the values of the RETAIN variables and
  gives every other variable its initial value, as Stop and Start do; a cold restart gives every
  variable its initial value, RETAIN included. Each names the target and asks first. They are greyed
  out while the target cannot be restarted, for example before you connect.
- **Simulation speed** — under the toolbar: the speed the simulation runs at, for example **1×** for
  real time or **5×**. Click the value to change it. On a runtime that VS Code does not start, the row
  says what to do first while the speed cannot change: **Connect first**, **Download first** or
  **Start first**; **Real time only** for a runtime with a real clock or real I/O; and the speed with
  the reason while the program is paused, for example **1× · Paused**. The new speed applies at once
  and is saved in the project's `simulation.toml`.

The sidebar and **Devices & Connections** share one connection. On an external
controller, **Stop** stops the program and keeps the connection. **Disconnect**
leaves the program alone. For the Simulator and managed local runtimes, VS Code
starts and stops the process itself.

**Starting…** and **Stopping…** mean the controller has yet to confirm the new
state. Wait for **Running** or **Stopped**. If the reply is lost, truST reads
the controller status and keeps waiting for confirmation without repeating the
command. If truST cannot verify the installed
program, check the connection. Start, Download and Online Change wait for a
successful read. You can still stop the running program with the required
permission and confirmation.

A control that cannot act now is greyed out: hover it to see why, for example *"Connect to the target
first."* On a runtime, Stop, the restarts, Download and Online Change name the target and ask first. A
line under the bar appears only when the target needs attention, for example when it cannot be reached
or its program faulted. The status bar names the target and its state the same way, for example
`truST: Line 3 running`.

## Run on the simulator

Click **Start**. truST runs the program on the simulator in a debug session.

- The status bar says `truST: Simulator running` beside the session's name.
- VS Code's debug toolbar appears at the top, with pause, the step buttons, restart and stop.
- The Run and Debug view lists the program's tasks as running.
- The active Structured Text editor shows running values beside variables. Pause to inspect the
  stopped frame, then choose Continue to return to live values.
- **Live Values** opens on the program's inputs, outputs and memory, updated every scan.

![The simulator running: the debug toolbar, the tasks Cycle and ScreenTask running, and Live Values with P1.Counter counting](../assets/images/vscode/vscode-run-simulator-running.png)

*Start on `examples/memory_marker_counter`: its tasks run, and Live Values shows `P1.Counter` and
`P1.CounterLatched` counting with the scan.*

**Stop** ends the simulator session you started, even if a status update is still pending.
Other debug sessions stay open. To apply a saved edit while the simulator runs, use **Online Change**.

If a start fails, the simulator stays stopped, its dot turns red, and the line under the controls says
why until the next Start.

In [Live Values](live-values.md) you watch and drive the I/O while it runs; set a breakpoint and use
[Debugging In VS Code](debugging-in-vscode.md) to step through the logic.

## Related

- [Debugging In VS Code](debugging-in-vscode.md)
- [Live Values: write, force, release](live-values.md)
- [Build, Validate, Test](build-validate-test.md)
- [Runtime UI And Control](runtime-ui-and-control.md)
