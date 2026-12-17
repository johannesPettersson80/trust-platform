# Devices & Connections

**Devices & Connections** is the single front door for everything truST talks to — field devices, brokers,
PLCs, fieldbuses, and other runtimes. It shows your whole communication topology as a node graph, and lets
you add and configure a device without editing TOML by hand.

> Earlier versions of truST used a flat "Communication" panel of cards. That panel has been replaced by
> this graph. If a guide still mentions the *Communication panel*, it means Devices & Connections.

## Open it

In the truST view, click **Devices & Connections**. The graph opens as an editor tab titled
**truST · Devices & Connections**.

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

- **Search** — find a node, link, or fault.
- **Filter** — show or hide protocols. Filtering never hides a faulted device.
- **Discover** — scan for devices, servers, and other runtimes. *Discovered* means *seen*, not connected
  or live.
- **+ Add** — open the device/connection picker for the selected or default runtime.
- **Edit** — edit mode, which shows **+** on each runtime to add a device or service there; **Done**
  leaves it.

## Add a device

Click **+ Add** and pick a protocol. truST renders a typed form from the runtime's own schema (labels,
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

If a host has no runtime yet, its one action is **Set up runtime…**: connect a runtime that runs, run one
on this computer, or install truST on another computer over SSH ([Install On Target](../operate/install-on-target.md)).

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
