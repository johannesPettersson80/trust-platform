# Devices & Connections

**Devices & Connections** is the single front door for everything truST talks to — field devices, brokers,
PLCs, fieldbuses, and other runtimes. It shows your whole communication topology as a node graph, and lets
you add and configure a device without editing TOML by hand.

> Earlier versions of truST used a flat "Communication" panel of cards. That panel has been replaced by
> this graph. If a guide still mentions the *Communication panel*, it means Devices & Connections.

## Open it

In the truST view, click **Devices & Connections**. The graph opens as an editor tab titled
**truST · Devices & Connections**.

## Add a computer

Click **Search for devices**. USB devices, computers and services on reachable
networks appear as temporary cards. Check the name, address and detected
protocols. **Search details** shows which sources ran, timed out or were skipped.
Choose **Add host** on the computer to keep. **Dismiss** clears the preview.
Existing runtimes appear automatically. A discovered runtime can announce
itself without offering a control address. The canvas shows what it reported.
For a missing computer, choose **Edit**, then **+** outside the existing
computer frames and **Add computer by address**.

A saved computer appears beside **This computer** even if it has no runtime.
To install or attach a runtime manually, choose **Edit** and click **+** in
the empty slot inside that computer. Choose **Install a runtime** to
[install truST over SSH](../operate/install-on-target.md#install-from-vs-code)
or **Connect existing runtime** to enter a control address. A forwarded
control port belongs to the computer you selected.

For a local program, use the empty slot in **This computer**. Name the
program and choose its starting project. Select its new card and choose
**Start**. The next empty slot is available in **Edit**.

For a USB controller running truST, click **Connect…** on its discovery card.
Check the port before confirming **Connect runtime**. To enter a port manually
choose **Edit**, use **+** outside the computer frames and choose **Connect existing runtime**. Enter an address,
for example `serial:///dev/ttyACM1` on Linux or `serial://COM5`
on Windows. A controller that only reports its status can still show its program and
I/O drivers. Select a driver to check what the runtime reported. An unknown
connection state means the runtime supplied no evidence of that field connection.

The lines labelled **Control** show which runtimes answer this computer, and how
it reaches them. The controller bar shows which single runtime the editor has
selected. A Mesh peer can keep exchanging values when the editor loses access to
that runtime. Those connections are shown separately.

The canvas also shows configured Siemens S7 and EtherNet/IP connections. Each
connection belongs to a runtime. When that runtime reports its live state, the
card shows it. A cloud policy can use mesh transport without being a live mesh
peer. Check the labels and follow the wires to see which devices share a broker
or mesh.

## Read the graph

![Devices & Connections: This computer, with the stopped Simulator as the run target and a simulated I/O endpoint](../assets/images/vscode/vscode-devices-overview.png)

*Devices & Connections shows your whole topology as a node graph — here the shipped project `examples/memory_marker_counter`: one host, one runtime (the Simulator, Stopped, shown grey), and a Simulated I/O endpoint. Nothing is green until the runtime is running and the connection is proven.*

The graph nests **Host → Runtime → Endpoint**:

- **Host** — the machine the runtime runs on: **This computer** for the one VS Code runs on, `Computer
  <IP>` for another computer, or a chip's name and address. Its badge is *reachability* (**Reachable**),
  not the runtime's run state.
- **Runtime** — your runtime, or the **Simulator** while it is the run target (badge **Run target**), as
  here; shown **Stopped** in grey until you start it. truST never shows a fabricated green: a node is
  green only when it is genuinely running/connected.
- **Endpoints** — each device or service on the runtime, with a role badge (here **Simulated I/O**, role
  **I/O**).
  As you add devices, Modbus, MQTT, OPC UA, and other endpoints appear here, and the external systems they
  link out to render as connected nodes. A Rust service with a service token of a running runtime shows
  as a **Rust service** endpoint named after the service, role **CLIENT**: **Connected** while its
  heartbeats arrive, with the age of the last one as its detail (`last heartbeat 0.4 s ago, every 0.5 s`),
  and **Configured** until its first heartbeat.

Runtime and resource names do not have to be globally unique. If two hosts or
containers both run a runtime named `RESOURCE`, Devices & Connections keeps
their endpoints, configured mesh peers, link health, and link detail attached
to the correct owner. This also applies when older topology snapshots are
combined; internal identity normalization is never shown as a product label.

The footer summarizes the topology (**1 host · 1 runtime · 1 endpoint**).

## Toolbar

- **Find on canvas** locates a node, link or fault.
- **Filter** — show or hide protocols. Filtering never hides a faulted device.
- **Search for devices** finds hardware on USB and the network. A serial port
  alone does not establish that a runtime is running. Open **More search options**
  to choose a runtime to search from or enter a known network address.
- **Edit** shows a plus at each available destination. **Done** returns to the normal view.

## Control a PLC program

Select the runtime card. **Set as run target** selects the PLC. **Connect**
checks the connection and selects that PLC on success. The plug beside
**Target** and the inspector use the same connection. A reachable PLC can
still be disconnected from this window. Selecting another target closes the
connection to the previous external PLC. Its program keeps its state. To
return, select it and press **Connect** again. Live Values shows **Connected**
and the current scan for that PLC when its values arrive.

Connecting to another PLC first checks that PLC, then closes the previous
target's debugger or stops its local Simulator. If the previous session
cannot end, truST keeps the previous target selected. Check the target
shown above Live Values before editing I/O.

For a controller that stays online when its program stops, use **Start**
or **Resume** and **Stop** in the inspector or the sidebar. If the controller
is empty, use **Download** in the sidebar first. A stopped PLC stays connected.
Confirm the named target before stopping a program. Its outputs take their
configured stop state. While the command is pending, the card shows
**Starting** or **Stopping** until the PLC confirms its state.

**Debug** attaches the debugger. **End Debug** leaves the connection open.
**Disconnect** leaves the PLC program in its current state. You can use
**Live Values** even when the controller has debugging disabled. In that case
the notice in Devices & Connections explains why **Debug** is unavailable.
It clears when you disconnect.

See [the controller bar](../operate/debugging-and-runtime-panel.md) for
program transfers, status messages and the local Simulator.

## Add a device

Click **Edit**. On the intended runtime, click the empty **+** slot and pick a protocol.
The picker names the computer and program. You can work on several programs
without changing the run target. **Save** writes to the program’s own project.
**Apply to running runtime** sends the change to the named controller.
On an existing connection, its own plus offers supported items such as channels or tags.
truST renders a typed form from the runtime's own schema (labels,
defaults, validation), so you fill in fields instead of writing config.
See the per-protocol guides for each one:

| Need | Protocol |
| --- | --- |
| Connect to a Beckhoff/TwinCAT PLC, or expose truST to TwinCAT | ADS / TwinCAT |
| Expose runtime variables to SCADA, HMI, or a historian | OPC UA |
| Read/write register-oriented equipment | Modbus TCP |
| Publish or subscribe through a broker | MQTT |
| Connect truST runtimes together | Discovery, Mesh / Zenoh, Realtime T0, Runtime cloud |
| Wire local hardware, or test without hardware | EtherCAT, GPIO, Simulated I/O, Loopback I/O |
| Publish telemetry/evidence records | OpenOT |

An empty computer shows **No runtime**. Choose **Edit** to see where you can add one.

Secret fields (passwords, tokens) are never sent over an untrusted remote plain-TCP control channel — use a
same-host runtime endpoint, a `tls://` endpoint with an Admin token, or apply the configuration on the runtime
host. Over `tls://` they travel encrypted, and the runtime takes them only from an Admin, such as VS Code with
the token of a runtime that it installed over SSH; another role gets *Secret fields cannot be sent over an
untrusted runtime control channel.*

## Change or remove a connection

Select a connection and choose **Edit settings**. **Save**, **Enable**, **Disable**, **Remove** and
**Apply to running runtime** act on that connection only: **Save**, **Enable**, **Disable** and **Remove**
change the project's files, and **Apply to running runtime** changes the running runtime. If another
window, a text editor or the Web IDE has changed or removed the connection since the form opened, truST
refuses the action and writes nothing: *This connection changed since it was shown; open it again.*
Select the connection again to see what the project holds now.

The form shows the settings that the project's files hold for the connection, so that **Save** changes
only what you changed. A runtime on a board or another computer that runs the project is drawn once, on
its computer, with the connections of the project's files. A runtime deployed from another folder or to
a board keeps the settings of its last deploy. While it runs other settings for the connection than the
project's files hold, the form says so above its fields, and the connection's summary shows the settings
that it runs: **Save** writes the form's settings into the project's files, and **Apply to running
runtime** applies them to the running runtime. A connection that only the running runtime reports shows
the runtime's settings.

## Next

- [Protocol Matrix](protocol-matrix.md)
- [External Systems](external-systems/index.md)
- [Runtime To Runtime](runtime-to-runtime/index.md)
- [Devices And Fieldbus](devices-and-fieldbus/index.md)
