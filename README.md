<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/public/assets/images/brand/trust-logo-dark.svg">
    <img alt="truST" src="docs/public/assets/images/brand/trust-logo.svg" width="300">
  </picture>
</p>

<h3 align="center">IEC 61131-3 Structured Text in VS Code, compiled to native code</h3>

<p align="center">
  Write, run and debug PLC programs on Linux, macOS, Windows and microcontrollers.
</p>

<p align="center">
  <a href="https://johannespettersson80.github.io/trust-platform/"><img alt="Documentation" src="https://img.shields.io/badge/docs-live-0f766e.svg"></a>
  <a href="https://marketplace.visualstudio.com/items?itemName=trust-platform.trust-lsp"><img alt="VS Code Marketplace" src="https://img.shields.io/badge/VS%20Code-Marketplace-007ACC.svg"></a>
  <a href="https://github.com/johannesPettersson80/trust-platform/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/johannesPettersson80/trust-platform?display_name=tag"></a>
  <a href="https://github.com/johannesPettersson80/trust-platform/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/johannesPettersson80/trust-platform/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="LICENSE-MIT"><img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg"></a>
</p>

<p align="center">
  <a href="https://johannespettersson80.github.io/trust-platform/">Documentation</a> ·
  <a href="https://johannespettersson80.github.io/trust-platform/start/installation/">Install</a> ·
  <a href="examples/README.md">Examples</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <img src="docs/public/assets/images/readme/core-loop.gif" alt="Structured Text in VS Code: a hover and completion, Start compiles the program and runs it on the simulator, Live Values forces a level, and the debugger stops at a breakpoint and steps" width="100%">
</p>

truST is an open platform for IEC 61131-3 Structured Text. You write programs in VS Code with a
complete language server. `trust-runtime` compiles each program ahead of time into native machine
code for the computer or chip that runs it, and runs it in a scan cycle. The debugger, Live Values
and the operator screens all work on the running program.

The aim is PLC programming as open and dependable as modern software: one plain-text project that
you review, version and test like any other code.

## Why truST

| If you need | truST gives you |
| --- | --- |
| A modern editor for Structured Text | a language server in VS Code: diagnostics as you type, completion, hover, go to definition, references, rename across files and formatting |
| PLC programs on ordinary computers | `trust-runtime`: native code on Linux and macOS, on x86-64 and AArch64, and on Windows x86-64 |
| A small controller | the ESP32-C6 firmware, a complete truST runtime that you install over USB |
| Code from another PLC | vendor profiles for CODESYS and TwinCAT, Siemens SCL and Mitsubishi GX Works3, and PLCopen XML import and export |
| To see inside a running program | breakpoints, stepping, the call stack and variables on the compiled program, and Live Values to read, write and force I/O |
| Operator screens | the HMI Builder in VS Code; the runtime serves the screens at `/hmi`, with trends and alarms |
| Field devices | Modbus TCP, MQTT with Sparkplug B, OPC UA, Siemens S7, EtherNet/IP, Beckhoff ADS, EtherCAT, CAN and GPIO, all set up on one canvas in VS Code |
| Process data in a database | OpenOT records values, alarms and messages in SQLite, PostgreSQL, TimescaleDB, MySQL, MariaDB, SQL Server or InfluxDB 3 |
| Tuned control loops | `Control.PID`, simulated plants and Control Studio, which identifies, tunes, validates and applies |
| PLC code in CI | a command line that builds, tests, deploys and rolls back, and Structured Text unit tests with JUnit output |

## Quick start

**In VS Code**

1. Install the extension: `code --install-extension trust-platform.trust-lsp`, or search for
   *truST* in the Marketplace.
2. Run **truST: Create Project** from the Command Palette, or open one of the
   [examples](examples/README.md).
3. Press **Start** in the truST side panel. It compiles the program and runs it on the simulator.
   The extension carries the compiler and prepares it when you open the project.
4. Watch values update in the Structured Text editor or open **Live Values** for the I/O.
   Set a breakpoint with **F9** and step through the scan. Use **Stop** to end the simulation.

**From the command line**

```bash
trust-runtime new --parent . --name my-plc   # create a project
trust-runtime build --project ./my-plc       # compile it to native code for this computer
trust-runtime play --project ./my-plc        # run it
```

A new project serves its web UI on `http://127.0.0.1:8080`: the browser IDE at `/ide` and the
operator screens at `/hmi`. No Rust installation is needed: the extension installs the compiler
toolchain when a project opens, and `trust-runtime` on the first build, also without a network connection
(`trust-runtime toolchain install --from trust-toolchain-<platform>.tar.gz`).

**On a Linux computer**

Open **truST → Devices & Connections** and choose **Search for devices**. Choose
**Install truST** on the computer that it finds. The runtime then stands in that
computer on the canvas, connected. **Add runtime** in the head of the computer
puts another runtime on it.

Select the runtime under **Target** and
use the plug beside it to **Connect**, or connect from its card in **Devices &
Connections**. Both share one connection. **Live Values** works as soon as you connect. Choose **Debug**
to attach the debugger separately.

If the controller is empty, choose **Download**, then **Start**. On a
controller that stays connected when stopped, either view can start or
stop the program. **Starting** and **Stopping** stay visible until the
controller confirms the change. If truST cannot verify the installed
program, it blocks **Start**, **Download** and **Online Change** until
the check succeeds. You can still **Stop** a running program if authorized.

To add a device, choose **Add device** on the runtime that will use it. The
window lists what that runtime can use, and a short form asks for the rest:
the address, and the values that your program needs, by name. truST declares
them for the program. **Test** tries the connection from where the program
will run. For an OPC UA server or a TwinCAT controller, **Choose variables**
lists what it has. See
[Add A Device](https://johannespettersson80.github.io/trust-platform/connect/add-a-device/) and
[Install On Target](https://johannespettersson80.github.io/trust-platform/operate/install-on-target/).

## Features

### Write Structured Text

IEC 61131-3 Structured Text, with classes, interfaces, methods and namespaces. The language server
checks the program as you type and knows every symbol of the project and its libraries.

- Completion, hover, go to definition, find references, rename across files and formatting.
- The project's configuration files, such as `runtime.toml` and `io.toml`, get hover, completion and
  checks in VS Code, and a variable's name in them links to its declaration and follows a rename.
- Write in VS Code, in the browser IDE that a runtime serves at `/ide`, or in Neovim, Zed and other
  editors through the language server.
- Visual editors for Ladder, SFC, Blockly and statecharts keep a Structured Text companion in the
  project.
- Libraries: OSCAT, PLCopen Motion, and truST's control, plant, alarm, HMI and communication
  libraries; share your own through a package registry. A library can bring Rust code for its
  function blocks: a program gets the code of the blocks that it uses, and `trust-runtime build`
  shows how much of the program each library takes.

<img src="docs/public/assets/images/readme/editor.png" alt="Completion while Structured Text is typed in VS Code, with the problem count updated as you type" width="100%">

[Program in VS Code](https://johannespettersson80.github.io/trust-platform/start/program-in-vscode/) ·
[Editors](https://johannespettersson80.github.io/trust-platform/start/editors/) ·
[Libraries](https://johannespettersson80.github.io/trust-platform/develop/libraries/)

### Bring existing code

- The language server and simulator recognize mixed-case Structured Text file extensions.
  The web IDE analyzes `.pou` files alongside `.st` files.
- Vendor profiles read the Structured Text of CODESYS and TwinCAT, Siemens SCL and Mitsubishi GX
  Works3: their syntax, naming and formatting, with each vendor's known limits written down.
- PLCopen XML import and export, with a migration report of what was carried over and what was not.
- Use `trust-runtime siemens plan --project DIR --json` to inspect declared tasks, call order,
  instance ownership and I/O before migration. Trace counter calls, conditional writes and shared
  DINT values to their source. The preview flags overlapping bit addresses. Supply an inventory
  with `--target` to compare scheduling with the single-task 50 ms reference. The preview is read-only.
- CODESYS socket code with non-blocking sockets builds and runs unchanged under the CODESYS
  profile: `SysSockCreate`, `SysSockConnect`, `SysSockSend`, `SysSockGetHostByName` and the other
  `SysSocket` calls, with or without their namespace. The
  [Comm library's manual](https://johannespettersson80.github.io/trust-platform/develop/libraries/comm/#syssocket-codesys)
  lists the limits.

[Migrate](https://johannespettersson80.github.io/trust-platform/migrate/) ·
[Vendor profiles](https://johannespettersson80.github.io/trust-platform/develop/vendor-profiles/)

### Run it anywhere

Structured Text is translated into Rust and compiled with a pinned `rustc` into native code for
x86-64, AArch64 and RISC-V. Programs are not interpreted.

- The simulator in VS Code, `trust-runtime` on a computer, or a truST runtime on a chip: the same
  program and the same project.
- IEC configurations, resources and tasks with their intervals and priorities; RETAIN values that
  survive a restart and a power loss; a watchdog and defined fault handling.
- The simulator runs the program against simulated I/O, scripted scenarios and injected faults.
  Reading I/O after advancing the command-line simulator returns the last completed scan.
- The compiler toolchain ships inside the VS Code extension and is checked against its manifest;
  you never install Rust yourself.
- The runtime also comes as a WebAssembly module that a host drives: a browser page, Node.js or a
  co-simulation tool. Programs, Rust POUs included, build for it with `--target wasm32v1-none`.

[Build, validate, test](https://johannespettersson80.github.io/trust-platform/operate/build-validate-test/) ·
[Simulation](https://johannespettersson80.github.io/trust-platform/operate/simulation/) ·
[ESP32-C6 getting started](https://johannespettersson80.github.io/trust-platform/hardware/esp32c6-getting-started/) ·
[WebAssembly host](https://johannespettersson80.github.io/trust-platform/hardware/webassembly-host/)

### Debug and watch

The debugger works on the compiled program, on the simulator and on a runtime.

- Set or clear a breakpoint with **F9** or a click in the editor gutter. The values in the source
  follow the running program until it pauses, then show the selected frame.
- The truST pane's **…** menu offers **Warm Restart** and **Cold Restart**. Both ask first.
  Warm Restart keeps retained values. Cold Restart resets them.
- Live Values reads, writes and forces inputs, outputs and memory while the program runs.

<img src="docs/public/assets/images/readme/debugger.png" alt="The debugger stopped in the compiled tank program after a breakpoint, with its locals, call stack and breakpoints" width="100%">

[Debugging in VS Code](https://johannespettersson80.github.io/trust-platform/operate/debugging-in-vscode/) ·
[Live Values](https://johannespettersson80.github.io/trust-platform/operate/live-values/)

### Operator screens

The HMI Builder designs operator screens in VS Code, stored as TOML pages that diff and review like
code. The runtime serves them at `/hmi`: process pictures, faceplates, trends, and an alarm library
after ISA-18.2 and EEMUA 191. The Plant library's pumps, valves, instruments, loops and sequences
come with their operator panels. The display fits a phone, upright or sideways, and a link or a QR
code on the machine opens a page or a piece of equipment directly.

<img src="docs/public/assets/images/readme/hmi-builder.png" alt="The HMI Builder in VS Code: components on the left, the tank's level picture with its setpoint and pump on the canvas, and the page's settings on the right, in Live mode on the simulator" width="100%">

<img src="docs/public/assets/images/readme/hmi-operation.gif" alt="The process picture of the hmi_equipment example at /hmi: an operator logs in, opens the LIC-101 faceplate and raises the setpoint, and the level follows in the trend and in the tank" width="100%">

<em>The <a href="examples/hmi_equipment/README.md">hmi_equipment</a> example live at <code>/hmi</code>: an operator raises
LIC-101's setpoint, and the level follows.</em>

[HMI Builder](https://johannespettersson80.github.io/trust-platform/develop/hmi-builder/) ·
[Operator guide](https://johannespettersson80.github.io/trust-platform/operate/operator-guide/)

### Devices, data and fleets

- Modbus TCP, MQTT with Sparkplug B, OPC UA, Beckhoff ADS, EtherCAT, CAN and GPIO.
- Siemens S7-300, S7-400, S7-1200 and S7-1500 over S7 communication (PUT/GET), and Logix
  controllers, ControlLogix and CompactLogix, over EtherNet/IP. Both drivers are tested against
  simulated controllers so far, as the protocol matrix records.
- The program opens TCP and UDP connections of its own with `Comm.TcpClient`, `Comm.TcpServer` and
  `Comm.UdpSocket`, and Devices & Connections shows each TCP connection's state, traffic and latest
  error with its cause.
- Devices & Connections in VS Code shows a machine on one canvas: its computers and chips, the runtimes on them, and the
  devices of each. It finds what is on the network and on USB, installs truST, says in plain words what is wrong and what
  helps, and changes every setting of a project.
- OpenOT records values, alarms, messages and the audit trail in SQLite, PostgreSQL, TimescaleDB,
  MySQL, MariaDB, SQL Server or InfluxDB 3, over CA-verified TLS to a database server.
- Prometheus metrics and historian files for monitoring.
- Discovery and pairing between runtimes, data sharing over Zenoh, and fleet federation.

<img src="docs/public/assets/images/readme/devices-and-connections.png" alt="Devices &amp; Connections in VS Code: a computer with the Simulator and two running runtimes, Filling and Capping, each connected to a device of its own, a Modbus device and a Siemens PLC, and both to one MQTT broker" width="100%">

[Protocol matrix](https://johannespettersson80.github.io/trust-platform/connect/protocol-matrix/) ·
[Add a device](https://johannespettersson80.github.io/trust-platform/connect/add-a-device/) ·
[Databases](https://johannespettersson80.github.io/trust-platform/operate/openot-database-persistence/) ·
[Siemens S7](https://johannespettersson80.github.io/trust-platform/connect/external-systems/s7/) ·
[EtherNet/IP](https://johannespettersson80.github.io/trust-platform/connect/external-systems/ethernet-ip/) ·
[Comm library](https://johannespettersson80.github.io/trust-platform/develop/libraries/comm/)

### Operate in production

- Install, update or remove truST on a Linux computer over SSH from VS Code, from the computers that
  **Search for devices** finds, and control its runtime from another computer over TLS (`tls://`), where every
  tool checks the runtime's certificate against its recorded SHA-256.
- Deploy to a runtime and roll back, and change a running program online.
- Operators log in at `/hmi` with their roles, and an audit log, once switched on, records control
  actions, operator writes and deployments.
- Roll a project out to a fleet of runtimes with per-site settings, back up and restore a runtime,
  and install without a network connection.

[Install on a computer](https://johannespettersson80.github.io/trust-platform/operate/install-on-target/) ·
[Deploy and roll back](https://johannespettersson80.github.io/trust-platform/operate/deploy-rollback/) ·
[Audit log](https://johannespettersson80.github.io/trust-platform/operate/audit-log/) ·
[Fleet rollout](https://johannespettersson80.github.io/trust-platform/operate/fleet-rollout-and-templating/)

### Control engineering

`Control.PID` is a documented PID function block, and simulated plants bring dynamics, actuator
limits, delays, disturbances, noise and faults through ordinary PLC I/O. Control Studio identifies
a plant from experiments, tunes and validates a controller against the model, applies it to a
running loop with a bumpless transfer, and restores the previous settings when needed. A control
course of 89 runnable lessons goes from feedback basics to state-space, predictive and adaptive
control.

<img src="docs/public/assets/images/readme/control-studio.gif" alt="Control Studio on the PID commissioning example: Identify runs a step test and fits a model, Tune proposes a PI controller, the frequency response, Validate passes every requirement, and Apply transfers the settings to the running loop" width="100%">

[Control Studio](https://johannespettersson80.github.io/trust-platform/operate/control-studio/) ·
[Control course](examples/control/README.md)

### Automation

- A command line for creating, building, testing, deploying and rolling back projects, ready for
  CI.
- Structured Text unit tests with human, JSON, TAP and JUnit output.
- A JSON-RPC Agent API and editor AI tools that work on typed truST interfaces.

[Automate with the command line](https://johannespettersson80.github.io/trust-platform/start/automate-with-cli/) ·
[CI/CD](https://johannespettersson80.github.io/trust-platform/operate/ci-cd/)

## Examples by task

| Task | Examples |
| --- | --- |
| A first program | [conveyor](examples/conveyor/README.md): press Start and watch it run in Live Values; the [tutorials](examples/tutorials/README.md), from the first lines of Structured Text to unit tests |
| Seeing inside a running program | [memory_marker_counter](examples/memory_marker_counter/README.md): Live Values, breakpoints and the scan cycle |
| Operator screens | [hmi_equipment](examples/hmi_equipment/README.md), [hmi_tank_level](examples/hmi_tank_level/README.md) |
| A complete plant | [room_heating](examples/room_heating/README.md) |
| Tuning a loop | [control-pid-commissioning](examples/control-pid-commissioning/README.md), the [control course](examples/control/README.md) |
| Field devices | [communication](examples/communication/README.md), [raspberry-pi](examples/raspberry-pi/README.md) |
| Motion | [plcopen-motion-single-axis](examples/plcopen-motion-single-axis/README.md) |
| Visual programs | [ladder](examples/ladder/README.md), [sfc](examples/sfc/README.md), [statecharts](examples/statecharts/README.md), [blockly](examples/blockly/README.md) |
| Tests and CI | [unit tests](examples/tutorials/10_unit_testing_101/README.md), [a CI pipeline](examples/tutorials/21_ci_cd_project_pipeline/README.md) |
| Coming from another PLC | [PLCopen XML](examples/plcopen_xml_st_complete/README.md), [Siemens SCL](examples/siemens_scl_v1/README.md), [Mitsubishi GX Works3](examples/mitsubishi_gxworks3_v1/README.md), [CODESYS](examples/codesys_frame_reader/README.md) |
| Libraries | [OSCAT](examples/OSCAT/README.md), [PLCopen Motion](https://johannespettersson80.github.io/trust-platform/examples/libraries-and-motion/), [Control](examples/control-pid-commissioning/README.md), [Plant](libraries/plant/README.md), [Alarm and HMI](examples/hmi_tank_level/README.md), [Comm](https://johannespettersson80.github.io/trust-platform/develop/libraries/comm/); every library's manual is under [Libraries](https://johannespettersson80.github.io/trust-platform/develop/libraries/) |
| Runtimes working together | [runtime_cloud](examples/runtime_cloud/README.md) |

Every example is a runnable project; [examples/README.md](examples/README.md) lists them all.

## Platforms

You write, build and debug programs on a computer, and a computer or a microcontroller runs them.
A microcontroller does not run the development tools: you program it from one of the computers.

| Platform | VS Code extension and command line | Runs PLC programs |
| --- | --- | --- |
| Linux x86-64, AArch64 and ARMv7 | yes | yes |
| macOS, Intel and Apple silicon | yes | yes |
| Windows x86-64 | yes | yes |
| WebAssembly | built from a computer above | yes: the runtime as a WebAssembly module that a host drives, such as a browser page or Node.js |
| ESP32-C6 | programmed from a computer above | yes: truST firmware, installed over USB, with Wi-Fi and firmware updates |
| STM32U5A9 | programmed from a computer above | not yet: the firmware builds; it has not run on hardware |

A Raspberry Pi runs the Linux AArch64 build, or under a 32-bit Linux the ARMv7 build; a board model
counts as qualified only after it has passed truST's device-in-the-loop tests. The ARMv7 build needs
a CPU with the 32 double-precision registers of VFPv3-D32, as every ARMv7 CPU with NEON and every
64-bit ARM CPU has; the ARMv6 Raspberry Pi 1, Zero and Zero W run neither build.
[Linux PREEMPT_RT](https://johannespettersson80.github.io/trust-platform/operate/preempt-rt/) is a
supported deployment, not a deterministic-latency certification: latency depends on the kernel,
the hardware and the workload. Hardware behaviour is proven on the target where it is tested; see
[Hardware](https://johannespettersson80.github.io/trust-platform/hardware/) and
[Supported chips](https://johannespettersson80.github.io/trust-platform/hardware/supported-chips/).

## Downloads

Every [release](https://github.com/johannesPettersson80/trust-platform/releases/latest) is built for
`linux-x64`, `linux-arm64`, `linux-armhf` (32-bit ARM), `darwin-x64`, `darwin-arm64` and `win32-x64`:

| Asset | Contents |
| --- | --- |
| VS Code extension (`.vsix`) | the extension with the language server, runtime, debugger, Control Studio and the compiler toolchain for that platform |
| `trust-runtime-<platform>` | `trust-runtime` (runtime and command line), `trust-dev` (tests, docs, agent workflows) and `trust-bundle-gen`, with install notes and a systemd unit |
| `trust-lsp-<platform>` | the language server, for other editors |
| `trust-toolchain-<platform>.tar.gz` | the compiler toolchain: `rustc`, `rust-lld`, the target libraries and the PLC program library, with a hashed manifest |
| `SHA256SUMS` | the checksum of every asset, with the release's provenance and conformance status |

## Documentation

| Start here | |
| --- | --- |
| [Install truST](https://johannespettersson80.github.io/trust-platform/start/installation/) | the extension, the runtime and the toolchain |
| [Program in VS Code](https://johannespettersson80.github.io/trust-platform/start/program-in-vscode/) | the main engineering workflow |
| [Build, validate, test](https://johannespettersson80.github.io/trust-platform/operate/build-validate-test/) | the command line and CI |
| [Protocol matrix](https://johannespettersson80.github.io/trust-platform/connect/protocol-matrix/) | choosing a communication path |
| [HMI Builder](https://johannespettersson80.github.io/trust-platform/develop/hmi-builder/) | designing operator screens |
| [ESP32-C6 getting started](https://johannespettersson80.github.io/trust-platform/hardware/esp32c6-getting-started/) | from a bare board to a running program |
| [Libraries](https://johannespettersson80.github.io/trust-platform/develop/libraries/) | OSCAT, PLCopen Motion and truST's own libraries |
| [Reference](https://johannespettersson80.github.io/trust-platform/reference/) | commands, configuration, diagnostics and APIs |

## Development

truST is written in Rust; PLC programs and libraries are written in Structured Text. Every runtime
and debugger behaviour is written down in a product specification and checked by native executable
tests ([specifications](docs/specs/README.md)); a claim that depends on hardware or on the
environment says what it was proven on.
Interpretations of IEC 61131-3 are recorded in [IEC decisions](docs/IEC_DECISIONS.md), and
deliberate deviations in
[IEC deviations](docs/IEC_DEVIATIONS.md). A release is tagged only after its exact commit has
passed formatting, Clippy, the documentation build, the full test suite and the VS Code tests.

## Contributing and support

- Contributions are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md) and the
  [Code of Conduct](CODE_OF_CONDUCT.md).
- Report security issues as described in [SECURITY.md](SECURITY.md).
- Questions and bugs: [GitHub Issues](https://github.com/johannesPettersson80/trust-platform/issues),
  or email <johannes_salomon@hotmail.com>.
- [LinkedIn](https://linkedin.com/in/johannes-pettersson)

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
