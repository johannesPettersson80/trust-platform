# 52 — Runtime components and library code

Status: decided by the owner on 18 December 2026. The details follow vendor practice under the
owner's delegation of the same day.
- **Review:** Codex reviewed this specification and its idea before any code, at the owner's
  request. Appendix A shows where each of its findings is settled.
- **The rule:** a compiled program holds only the code of the libraries its project selects and of
  the drivers its configuration uses. A runtime holds only the code that runtime itself uses (§1).
- **The model:** the vendors'. The runtime offers:
  - its core;
  - thin system components over the hardware and the operating system;
  - the board's own inputs and outputs;
  - its services.

  The protocol behaviour that only a library or a driver needs is compiled into the program that
  uses it (§3 to §6).
- **What a user sees:** the same blocks, the same behaviour, the same timing and the same project
  files. A program without the Comm library carries no socket code, and a firmware no longer
  carries every library's code (RC-03).
- **The checks:** each runtime declares its components. The build and the device refuse a project
  that needs one the runtime does not implement, naming it and the runtimes that have it (§7).
- **The order:** the kernel's interface, then Comm's sockets on computers and on the chips. Then
  the drivers' contract, and under it S7, EtherNet/IP, MQTT, Modbus and CAN. Each step is its own
  pull requests, with its specification text first and its size report (§10).

## Owner requirements

The owner's words of 18 December 2026, which this specification carries out:
- "but please, we shall have libraries, and ony the libraries you select shall be in the compiled
  program, isnt that how all vendors do it? what is going on?" The owner said this on learning that
  the Comm library's socket blocks put about 75 KB into every ESP32-C6 firmware, whether a program
  used them or not.
- "yes, make sure its very professioanl and as other vendors do it, we must be able to have a small
  runtime with only the code that runtime uses". This approved the same rule for the MQTT, Modbus
  and CAN drivers.
- "Do whats best and most professional, and lety codex review the changes in the spec and the idea
  before coding".

Earlier decisions that still hold:
- Application libraries "shall remain PLC/application libraries, not mandatory runtime components.
  … Optional implementations shall be linked only when needed" (specification 34 §3.3). The Comm
  engine and the drivers drifted from this sentence; this specification brings them back to it.
- No reduced functions, and no limits of a target's own (specification 34, owner requirements and
  ARCH-13). One released firmware per chip, holding every component the chip can hold (ARCH-14).
- Boards work exactly like trust-runtime (16 October 2026; specification 34 ARCH-11).
- The same results everywhere (specification 44 NX-04), and the record and replay of cycles
  (specification 48 Appendix C).

## 1. Decision and scope

**RC-01. The rule.** A program image holds the code of the libraries its project selects (the
`[dependencies]` of `trust-lsp.toml`) and of the drivers its configuration uses, and no other
library's or driver's code. A runtime holds its core, its system components, its board's own inputs
and outputs and its services (§3). It holds no code that only a library or a driver needs. The
runtime is a computer's `trust-runtime`, a chip's firmware or the WebAssembly runtime.

**RC-02. The model.** The vendors divide the work this way, each with its own mix: the runtime
offers system components, and libraries bring the protocol behaviour on top of them.
- **CODESYS:** its Modbus TCP client is an application library on the runtime's `SysSocket`
  component. Its OPC UA client library needs the runtime's OPC UA component.
- **Siemens:** CPUs carry the instructions `TCON`, `TSEND` and `TRCV`. The MQTT client `LMQTT` is a
  library whose blocks are copied into the user program, and they run on those instructions.
- **Beckhoff:** TF6310 is a PLC library together with a background connection server of the
  runtime.

truST's rule follows them. Hardware access, credentials, TLS, protocol stacks that a service shares,
and the services stay in the runtime. The protocol behaviour that only a library or a driver needs
is compiled into the program that uses it (RC-05).

**RC-03. What a user sees.** The blocks of every library keep their declarations, members, causes,
texts, events, timing and record and replay; specifications 42, 49, 50 and 51 still define them.
The project files keep their form. What changes:
1. A program that does not use a library carries none of its code, and a runtime carries no
   library's code. On the ESP32-C6 this keeps the chip sockets' block code out of every firmware,
   and later the MQTT, Modbus and CAN drivers' protocol code (§9).
2. Under the drivers' contract (RC-31), a driver kind that `io.toml` names for the first time works
   after the next build and download, as a device added to a CODESYS device tree does. A changed
   setting of a driver that the image holds works as today, without a build.

**RC-04. Scope.** This specification defines:
- the rule and the split between the runtime and the program (§3);
- the system interface that library code calls (§4);
- the contract of library code, which Comm's sockets follow first (§5);
- what a drivers' contract must settle before any driver moves (§6);
- the components a runtime declares, what an image needs, and the checks (§7);
- record and replay (§8), the size reports and limits (§9), and the order of the work (§10).

What each library or driver does stays in its own specification: 11 §6.5, 32, 42, 49, 50 and 51.
Each step of §10 rewrites the sections it changes in those specifications, before its code.

## 2. Terms

- **Runtime:** what is installed on a device and runs programs: a computer's `trust-runtime`, a
  chip's firmware or the WebAssembly runtime (specification 34 ARCH-14).
- **Component:** a part of a runtime, with a stable name and a version. It is the core, a system
  component, the board I/O or a service (§3). A runtime declares the components it holds (RC-41).
- **Core:** the kernel of specification 44 §8.1, with the control link and its protocol, the link
  registry (RC-15) and the event store (RC-16). The kernel is the loader, the scheduler and cycle,
  the process image, faults and the watchdog, retain and online change. Every runtime holds the
  core.
- **System component:** a thin layer over the hardware or the operating system that library code
  calls through the system interface (§4). They are:
  - the network, `net`;
  - a serial port, `serial`;
  - a CAN controller, `can`;
  - raw Ethernet frames, `ethernet-frames`;
  - the protocol stacks that a service and library code share (RC-05).
- **Board I/O:** the inputs and outputs of the device itself (RC-32).
- **Service:** a part of the runtime that serves people and other systems whether or not the program
  uses a library (RC-06).
- **Library code:** the Rust code that comes with a library. It is compiled into the program's module
  when the project selects the library (§5). A driver's protocol code is library code too (§6).
- **Operation, exchange and lifecycle:** the three parts of library code (RC-21).
  - The operation does the communication work, outside the scans.
  - The exchange moves data between the operation's state and the blocks, at the cycle's exchange
    point.
  - The lifecycle stops the library and carries it through online change.
  - A library whose blocks are links may add a fourth part, the diagnosis of its links (RC-26),
    which answers a tool's request outside the cycle.
- **Needs:** what a program requires of a runtime: the system families that its code calls, with
  their versions, and the board I/O and the services that its configuration uses (RC-42).

## 3. What the runtime holds and what the program holds

**RC-05. The split.** A part stays in the runtime when it does any of these:
- it reaches the hardware;
- it holds credentials, or carries TLS;
- it is a protocol stack that a service and library code share;
- it is needed without any library: to run programs, to serve people and other systems, or to
  discover devices.

A part that exists only because a library or a driver is used is that library's.

**RC-06. Ownership.** The step column refers to the order of §10.

| Part | Today | Belongs to | Step |
|---|---|---|---|
| Loader, scheduler and cycle, process image, faults and watchdog, retain, online change | core | core | — |
| The control link and its protocol, the event store, the link registry | core and services | core | — |
| `Comm.Link`: the program's view of the link registry, with switching off, testing and resetting a link (specification 42 §4) | the runtime | core, as a PLC's built-in diagnostic instruction is | — |
| Debugging, Live Values, deployment and the program store, access (tokens, roles, TLS, signatures) | services | services | — |
| Traces and the flight recorder, metrics, the historian (OpenOT), Identify | services | services | — |
| Discovery: mDNS, Bluetooth devices, the protocols' own discovery such as EtherCAT's and ADS's; the mesh, the cloud and the fleet | services | services | — |
| The web pages and the HMI, the OPC UA server, the ADS server, simulation and its `simulated` driver | services | services | — |
| The `loopback` driver | the runtime | core: no protocol | — |
| Sockets for TCP and UDP, name lookup, TLS transport with the runtime's credentials | inside the Comm engine and each driver | `net` | 2 to 4 |
| Serial ports, the CAN controller, raw Ethernet frames | inside the drivers | `serial`, `can`, `ethernet-frames` | 7, 8 |
| The OPC UA stack, which the server and the client share | the runtime (`opcua-wire`) | a system component | 8 |
| A chip's pins (digital, analog, counter, PWM), a computer's GPIO | drivers of the runtime | board I/O | — |
| `Comm.TcpClient`, `Comm.TcpServer` and `Comm.UdpSocket`: connections, retries, keep-alive, the exchange of the buffers, causes and texts, the diagnosis of their links; SysSocket's mapping onto them (specification 49 §14) | the runtime's socket engine | Comm library code | 3, 4 |
| `Comm.S7Get`, `Comm.S7Put` and the cyclic S7 driver of `s7.toml`, with their traffic framing and diagnosis | the runtime | library code | 6 |
| `Comm.EnipMessage` and the cyclic EtherNet/IP driver of `enip.toml`, with their traffic framing and diagnosis | the runtime | library code | 6 |
| The `mqtt`, `modbus-tcp` and `can` drivers of `io.toml` | two implementations: the computer runtime's and the chips' firmware | one crate of library code each, under the drivers' contract | 5, 7 |
| `modbus-rtu`, specified in specification 11 §6.5 and not built | — | library code on `serial` | 7 |
| The `ethercat` driver | the runtime (`ethercat-wire`) | library code on `ethernet-frames` | 8 |
| The OPC UA client; the ADS client, whose transport is its own | the runtime | library code: the OPC UA client on the shared stack, the ADS client on `net` | 8 |
| The compiler, the semantic model and the IDE (`trust-runtime build`) | the runtime's binary | the tools, not a component of a runtime (specification 34 BUILD-07) | 9 |

## 4. The system interface

**RC-10. Families and who may call them.** The system interface is a set of families. Each family
is a table of functions with a version (RC-41):
- `net` comes first (RC-12);
- `serial`, `can` and `ethernet-frames` come with the steps that first need them.

The kernel gives the tables only to the operation, the lifecycle and a library's diagnosis
(RC-21, RC-26). A scan, an initialization, a tool's entry and the exchange receive none. A scan
still calls only the five kernel functions, so its results stay determined by its inputs and its
time (NX-04). This is interface version 11 of specification 44 §8.2. Step 2 writes its binary
contract into specification 44 §5.4 and §8.2 before its code:
- the entry kinds and the meaning of their indexes;
- the tables' identifiers, layouts, versions and signatures;
- how errors are represented, and who owns a buffer;
- the admission checks: entries, duplicates, bounds, permissions and missing families;
- the budget, the stack and the place a fault is reported, for an entry without a Structured Text
  statement;
- the WebAssembly module's handling of the new entries.

**RC-11. Never waiting.** Every function returns at once, with its result, with "not yet", or with
a cause. Work that takes time, such as a connection, a name lookup or a TLS handshake, starts with
one call, and the operation asks for its result when the component reports it ready (RC-21).

**RC-12. `net`, version 1.** Its functions:
- open a socket of a kind (a TCP client, a TCP listener or a UDP socket) under its link name
  (specification 49 §9) and its connection policy (RC-13);
- connect a socket to a host and a port, where the host is a name or an address and `net` looks the
  name up;
- listen, and accept;
- send and receive on a connection;
- send to a host and receive from one on a UDP socket;
- read a socket's state: connected, the peer, the counters;
- set the options of specification 49 §4 to §6: the connection deadline and keep-alive;
- open TLS on a connection with a credential that the runtime's configuration names. Library code
  names the credential and never sees its key.
- close a socket.

For the diagnosis of a link (RC-26), `net` also:
- looks a name up under the socket's policy;
- says which entry of the policy allows a host and a port;
- finds the route to a host without sending anything, for UDP too;
- gives a connection's current information;
- runs a diagnosis's connection attempt one at a time with the block's own attempts, and keeps that
  order across a stop and a start.

`net` keeps the transport rules that specification 49 gives today:
- the 45 seconds in which a dead peer shows (§8 item 6);
- a computer's 16 KiB writes and 64 KiB of received bytes held per connection;
- one datagram delivered at a time;
- a chip's sockets and their 2 KiB each way (§10 item 2).

A socket's handle is a small integer that the kernel's registry holds (RC-24). The causes are those
of specification 49 §7.

**RC-13. Each connection carries its permission.** When a socket is opened, the kernel binds it to
a connection policy that the kernel itself checks; library code cannot choose its own authority.
- **A program's socket** follows `[runtime.sockets]` (specification 49 §3), with its UDP replies,
  its name rules and the rules for changing the lists while connections are open.
- **An explicit EtherNet/IP message** follows `[runtime.sockets] connect` (specification 50 §3).
- **S7** follows its own two checks (specification 51 §3).
- **A configured driver** reaches only the endpoints that its validated configuration names
  (specification 32 §2 and §3; specification 11 §6.5).

The module has no other way to the network: it has no operating system, no `std` and no `unsafe`
(specification 48 §5).

**RC-14. Traffic at the system layer.** Every byte passes through `net`, so `net` keeps each link's
counters, its latest traffic and its traffic file (specification 49 §8 item 3). The control
protocol's link requests read them from `net`. The traffic is staged with the operation's results
(RC-27). A protocol that frames its traffic, as S7 and
EtherNet/IP do (specification 51 §8, specification 50 §8), gives `net` its framing through a hook
that its step specifies (§10 step 6).

**RC-15. Links.** The core keeps the link registry: each link's name, state, latest cause and
counters (specification 42). Library code reports its blocks' state into it, staged with its results
(RC-27), so the tools and `Comm.Link` show what a block shows. The core fills `Comm.Link` as today
(RC-06).

**RC-16. Events.** Library code writes its events into the event store, staged with its results
(RC-27), with the logical time that specification 49 §8 gives them. An example is a connection's
history (specification 49 §8 items 1 and 2).

**RC-17. A chip's sockets.** A chip's sockets for programs, their number and their buffers come from
its chip file, and are reserved when the runtime starts (specification 49 §10 item 2, unchanged).
They are `net`'s memory, not the program's. A computer's sockets are the operating system's.

**RC-18. No network.** A runtime that implements `net` but has no network that the program may use
answers `NoNetwork` (specification 49 §10 item 2). An example is the WebAssembly runtime while its
host interface gives no sockets (specification 44 NX-19). A configured network that loses its
connectivity keeps specification 49's rules for connections, retries, timeouts and causes, such as
`Unreachable`, `ConnectionLost` and `PeerSilent`. Neither case is a missing component: only a
runtime built without `net` refuses such a program (RC-43).

## 5. Library code

**RC-20. Where it lies and how it is built.** A library carries its code as a Cargo crate in its
folder, named in its `trust-lsp.toml` as `[native] crate = "<folder>"`.
- **With or without a project crate:** the build compiles the crates of the selected libraries into
  the program's module. Generated layer 3 depends on them whether or not the project has a crate
  of its own (specification 48 §9).
- **Resolution:** the build resolves the whole graph of library crates under specification 14's rules
  for dependencies ("Dependency graph, trust, and lock integrity"). A library that a selected library depends on is
  selected with it, as SysSocket selects Comm.
- **Sources:** a library's crate, truST's own libraries' included, comes with its `Cargo.lock` and
  the sources of the crates it uses in its folder, so a build needs no network (specification 48
  RU-91). The crate is versioned and pinned with the library's Structured Text.
- **Locks:** the build uses the libraries' locks as they lie, and resolves no version itself
  (specification 48 RU-92). It refuses a graph whose locks disagree on a crate, naming the crate,
  unless the project's own crate pins it; the project then settles the graph with a crate of its
  own that depends on that crate at the version it chooses.
- **Records:** every crate appears in the audit and the image's crate table (specification 44
  §5.12, specification 48 RU-79).
- **Specification 48** RU-06, RU-41 to RU-44, RU-79 and RU-90 to RU-92 write this: a project
  without a crate of its own still compiles its libraries' crates.
- **Entries:** the build generates entries only for the block families the program instantiates.
  So a program with `Comm.TcpClient` alone links no UDP or server code, and a program without Comm
  links none.

**RC-21. Its three parts.**
- **The operation** does the communication work: connections, deadlines, retries, keep-alive, the
  movement of bytes, accepting clients. The kernel's communication scheduler runs it outside the
  scans: on a computer on the runtime's communication worker, as today's engine runs (specification
  49 §10 item 1), and on a chip in the network's poll (specification 49 §10 item 2).
  - It runs when one of its sockets is ready and when the next deadline it reported has passed.
    So a 100 ms retry is kept whatever the scan's interval.
  - Its work per call is bounded.
  - It touches only its own state and the system interface, never a variable of the program.
- **The exchange** moves data between the operation's state and the library's blocks. It runs at
  the cycle's exchange point, where the runtime exchanges with those blocks today: after the inputs
  are read and before the tasks run (specification 49 §4 item 2). It works through the kernel's
  exchange interface (RC-23). The order of the cycle's phases stays as it is today; each step that
  moves a part keeps its place in that order.
- **The lifecycle** carries the library through a stop, a restart, a removal and an online change,
  by the rules of specification 49 (§4 items 6 and 7, §5 items 5 and 6, §6 items 4 and 5), and
  RC-24. A start needs no call: the library's state starts at zero, and the operation's first call
  does what a start needs (specification 44 NX-29).

**Waking the operation.** The kernel also runs an operation in these cases:
- when its exchange hands it new work, such as a block's first `Enable` or a send request;
- when its exchange frees room, such as a receive buffer emptied by the program;
- when its lifecycle needs work;
- when a change to its connection policy needs action.

A wake that comes while the operation runs stays pending until the operation has served it. No such
work waits for another scan, for other sockets' activity or for a deadline, as today's worker is
woken.

The kernel never runs a library's operation and its exchange at the same time. The exchange's time
counts in the cycle, under the watchdog.

**Faults.** A fault in library code is the program's fault (specification 11 §6.6), naming the
library, the part and the place. Only the preparation of an online change differs: a failure there
refuses the change (RC-24); the swap runs no library code (specification 44 NX-29).
- **In an exchange,** it takes effect at once, before the tasks run.
- **In an operation,** the kernel holds it. It takes effect at the next exchange point, where that
  cycle's tasks do not run, or at an earlier stop, restart or replacement, before the program that
  owns it is retired.
- **In the lifecycle,** it takes effect at the transition that raised it.
- **At a stop or a restart,** the fault is reported and the outputs take their safe state, by the
  existing rules (specification 11 §6.6). A fault is never carried into another program.
- **Library faults are told apart from the scan's faults.** The trace records a library fault at
  its boundary (RC-50).

**RC-22. Its rules.** Library code is written with the SDK of specification 48 §4.5 (RU-93 to
RU-97) and follows the rules of Rust in the scan (specification 48 §5):
- `core` only;
- no heap;
- no `unsafe`;
- no panics, and faults instead.

A socket library's state is sized by the build, from the program's instances. A driver's is sized
when the program is loaded, under the drivers' contract (RC-31).

**RC-23. The exchange interface.** The build writes, for each library, the table of its blocks'
instances in the program: each instance's type, its base type, its path, its array indexes, its area
and offset, and its members' places. The kernel admits the table with the image.
- **Order:** it lists the instances in the order the runtime walks them today. That order is seen
  from outside: the servers on one port take their clients in it (specification 49 §5).
- **Checked access:** the exchange reads and writes the blocks only through the kernel. The kernel
  checks each reference and each in-out buffer as the runtime does today, so a buffer that fails a
  check gives `NoBuffer` as before (specification 49 §4 item 5).
- **Records:** the kernel sees every write of the exchange and records it as today's changes from a
  link (specification 49 §11, specification 42 §4 item 10).
  - An output is recorded only when its value changes, as a change of kind 1.
  - Each write of received bytes into a buffer is a change of kind 8: the referenced variable's
    path and type, the offset and the bytes, in the order of the writes.
  - An unchanged output, and a write of no bytes, make no record.

  So record and replay stay as they are (RC-50).
- **SysSocket:** its derived outputs and its single client follow specification 49 §14, with the
  library code.

**RC-24. Its state and its handles.** What library code keeps for each instance lies in the
library's own area, laid out by the build. Examples are a connection's handle, its state and its
timers. That state is not retained, a scan cannot see it, and it counts in the image's memory figure
(specification 44 §5). The kernel keeps a registry of the handles, by runtime and by installed
program.
- **Online change:** the kernel matches a surviving instance by its block family, its kind and its
  path. The endpoint that specification 49 names then decides, as today, at the first exchange after
  the change, on the inputs that the change carried into the block: the same `Host` and `Port` for
  a client, and the same `LocalHost` and `Port`, or `LocalPort`, for a server or a UDP socket, keep
  the connection, and another closes it (specification 44 NX-29). The block's next call binds its
  buffers again; only then are its sends taken, its received bytes delivered and its outputs
  written, and a send already accepted goes on.
  - It prepares the move of the matched handles without touching the running connections.
  - It moves them when the change commits, and closes the handles of instances that are gone after
    the commit.
  - A refused change leaves every connection as it was.
  - Pending sends, received bytes waiting, shared listeners and buffers that the next call binds
    again behave as specification 49 §4 item 6 says.
  - The state of a block family carries a version. A change keeps a matched instance's state,
    with its sends in progress, its timers and its counters, when the new library holds the same
    version.
  - When the version differs, the new library converts the state from the older version, in the
    new program's staged storage while the change is prepared.
  - A missing conversion, or a fault while converting, refuses the change, naming the block family
    and the reason. The running program, its fault state and its connections stay as they were. To
    install that version, the operator stops the program, installs the new one and starts it
    (specification 44 §12).
- **Stop, start and the debugger:** these follow specification 49 §4 item 7, §5 item 6 and §6 item
  5. Stopping closes the program's sockets and listeners, and starting opens them anew. Only the
  program's own sockets close: a driver's connections follow the drivers' contract.

**RC-25. Its texts.** A block's causes and their texts (specification 49 §7) are constants of the
library code, so they reach a device only with the library.

**RC-26. The diagnosis of its links.** The diagnosis of a TCP or UDP link (specification 49 §8 item
4) is Comm library code. It runs its steps through `net`, and `comm.diagnose` answers as
specification 49 §8 item 4 defines, with the same steps, results and cause. So a program without
Comm carries no diagnosis.

**RC-27. One consistent picture.** The operation keeps what it produces in its state, and `net`
stages the traffic. At the exchange point, the exchange writes the results into the blocks and
stages the links' states and the events, and the kernel publishes them with the traffic as one
snapshot (specification 44 NX-28): first the socket blocks and their links, then `Comm.Link` is
filled. Three things stay as they are today:
- the limits on what may wait;
- the debugger's hold, during which only a drain publishes (specification 44 NX-28);
- the final drain at a stop, a restart, a removal and an online change's swap.

## 6. Drivers

**RC-30. The principle.** A driver's protocol behaviour is library code: one crate for every
runtime, linked when the configuration names the driver's kind. The board I/O, `simulated` and
`loopback` are excepted (RC-32). One crate serves every runtime, so a driver behaves the same on a
computer and on a chip (specification 34 ARCH-11).

**RC-31. The drivers' contract comes first.** Before any driver moves (§10 step 5), this
specification gains the drivers' contract, and Codex reviews it as it reviewed this text. The
contract settles:
- **The lifecycle:** prepare, activate, the ordinary exchange (read before the tasks, write after
  them), and applying the safe state, with every configured safe frame of a CAN driver sent at once.
  It also covers keeping the safe state while stopped or faulted, and shutting down.
  - The kernel keeps the last committed output image, the deadlines and the confirmation.
  - The kernel tries every applicable driver after a failure (specification 11 §6.5 and §6.6).
- **Identify,** which works without scans.
- **Cyclic connections that outlive a stop,** as EtherNet/IP's do (specification 50).
- **Sizing at load:**
  - the driver's code checks its settings and computes the storage they need;
  - the runtime reserves and admits that storage before activation, and lends the driver checked
    buffers;
  - a change of settings alone needs no build, and on a chip it is a new deployment record without
    a new image;
  - a configuration that needs more than the device has is refused with the measured numbers,
    without any new limit.
- **A kind the image does not hold:** the runtime refuses it, naming the kind and saying to build
  and download the project.
- **`Comm.Link`'s commands:** switching a link off, testing it into a spare image, and the protocol's
  own state (specification 42 §4 items 6 to 9) reach a driver that is library code.
- **Today's gaps:** today's chip and computer drivers differ; for example, the C6 refuses MQTT over
  TLS and symbolic mappings. A shared crate does not close such a gap by itself. Each gap is
  reported with its measured cost, and the owner decides on the hardware (ARCH-13).

**RC-32. What stays in the runtime.**
- **Board I/O:** a chip's digital, analog, counter and PWM pins, and a computer's GPIO, are the
  device's own inputs and outputs. A controller's onboard I/O is likewise part of the controller.
- **`simulated`** belongs to the simulation service.
- **`loopback`** belongs to the core.

## 7. Components, needs and the checks

**RC-40. Three different things.**
- **The image's contents:** the libraries and the drivers whose code the image holds, which its
  crate table names.
- **The needs:** what the program requires of the runtime: the system families that its code calls,
  and the board I/O and the services that its configuration uses.
- **The effective configuration:** which services the runtime's own configuration switches on,
  which stays the runtime's at an install. For example, a computer keeps its own web settings.

The checks compare the needs with what the runtime implements. They do not look at the contents,
nor at the runtime's own service settings.

**RC-41. A runtime declares its components.** Each runtime declares the components it implements,
each with a stable name and a version.
- `capabilities` reports them with the rest of the device's descriptor (specification 11, the
  runtime device capabilities contract): exactly the components compiled into that runtime.
- A chip file lists them (specification 34 ARCH-14 and Appendix H.3).
- A computer build lists those its features hold.

**The catalogue** is specification 34 Appendix H.3's list:
- `engine`, the core, and the system components `net`, `serial`, `can`, `ethernet-frames` and
  `opcua-stack`.
- The board I/O: `gpio`, `analog`, `counter`, `pwm`.
- The services:
  - `control`, `live-values`, `debug`, `deploy`, `access`, `traces`, `identify`;
  - `discovery`, with Bluetooth devices, which `communication` carried until now;
  - `web-hmi`, `opcua-server`, `ads-server`, `mesh`, `cloud`, `observability`, `openot`,
    `simulation`.

**Versions:** a family's version is an integer. A runtime that implements version *n* of a family
implements every function of versions 1 to *n* unchanged. A change that is not an addition gets a
new family name.

**RC-42. An image declares its needs.** The image's signed section `NEEDS` (specification 44 §5.15)
and section 11 of the deployment record, version 5 (specification 34 §5.1.1), list only the system
families and their lowest versions; admission adds the needs that it derives from the configuration
that the runtime loads.
- **The image** lists the system families that its library code calls, each with the lowest version
  it needs, as the block families that the program instantiates declare them (specification 48
  RU-93). They are needs of the code itself: the signature covers them, and every path that admits
  the image checks them, the kernel's own checks included (specification 44 §10.2), whether a
  record comes with the image or not.
- **The record** lists the same system families, which must agree with the image's.
- **The configuration's needs** are the board I/O that its drivers use, such as `gpio`, `analog`,
  `counter` or `pwm`, and the services that it switches on, `debug` when it enables debugging and
  `traces` when it keeps a flight recorder. They follow from the configuration that the runtime
  loads, at each admission, so no stored copy can go stale: a chip's comes in its record, and a
  computer reads its own at each start.
- **What stays:** the Contracts section and its capability bits remain, so a program that needs the
  wall clock for `CURRENT_DT` is refused as it is today (specification 34 §5.1.1, specification 44
  §5.2).
- **Where they are checked:** at an install, at boot, at a restart that loads the program again and at
  an online change (specification 34 §5.1.1 admission step 5; specification 44 §10.2 step 5). A
  restart in place runs the program that was admitted, with the configuration it was loaded with.

**RC-43. The checks.**
- **The build** checks the needs against its target: a chip's file, the released runtime of a
  computer target, or for `wasm` (`wasm32v1-none`) the released WebAssembly module's versioned
  component list, identical to its `capabilities.components`, which the toolchain bundle carries
  (specification 44 §4.6). It refuses a project that needs a component the target does not
  implement, naming the component and the targets that implement it (ARCH-14).
- **The device** checks the needs, as RC-42 says, and refuses the same way. Its check is the last
  word, because a runtime may be built with fewer components (RC-45).
- **The tools that install a program,** `trust-runtime ctl install` and VS Code's download through
  `trust-lsp`, run the device's own check against its `capabilities` before the upload begins, and
  show its refusal (specification 34 §5.1.1).
- **A network that is absent, or that loses its connectivity, is not a missing component:** the
  blocks report what RC-18 says.

**RC-44. The released runtimes hold everything.** The runtime released for each platform implements
every component the platform can hold, with one released firmware per chip (ARCH-14). A platform
lacks a component only when its hardware does; that is reported, and the owner decides on the
hardware (ARCH-13). Removing code from a runtime into the libraries removes no function from any
platform.

**RC-45. A small runtime.** A runtime with fewer components is an explicit product build: a
computer's through the features of `trust-runtime`, a chip's through the features of its firmware.
It declares exactly what it implements, and RC-43 holds for it. Specification 34 BUILD-07 is one
such build: a runtime without the compiler, the semantic model and the IDE.
- Today the runtime's `full` feature pulls those crates, so the step of §10 restructures the
  features until that build exists.
- CI builds it in isolation.

There are no reduced platform profiles: a released runtime is never a small one.

## 8. Record and replay

**RC-50. Unchanged, with library faults.** The kernel records what the exchange writes into the
blocks, as the runtime's writes are recorded today (RC-23; specification 49 §11, specification 42
§4 item 10). A replay applies those writes at their cycles and runs no library code, so it has no
network and sends nothing.
- A library fault that took effect at an exchange point (RC-21) is recorded at that cycle's
  boundary. A replay raises it there without running library code, and checks the scan's own faults
  as specification 48 RU-60 says.
- A library fault outside a cycle, at a stop, a restart or a transition of the lifecycle, is
  reported at that boundary. The trace invents no cycle for it.
- The trace keeps its format for a program without library code. For a program with library code
  it is format version 2 (specification 48 Appendix C): its fault record tells a library fault from
  a scan fault, and it keeps the tables that name the library, the block and the instance.

## 9. Sizes

**RC-60. Every runtime's size by component.** Each runtime build reports its size by component,
from the linker's map: the flash and RAM of each component. A chip file gives a limit for each of
its firmware's components, and CI refuses a firmware that passes one. A limit changes only in a
reviewed pull request that says why.
- **The parts of a report** are the components of RC-41 and these, for code that is no component's:
  - `platform`: the chip's adapter, the firmware's start and its loop, and the libraries that drive
    the chip;
  - `network`: the chip's network with its manufacturer's radio code, until step 4 makes it `net`;
  - `drivers`: the drivers of `io.toml` that are no board I/O, until step 7 moves the chips' into the
    programs that use them;
  - `shared`: the code of others that more than one part uses, such as Rust's library, the readers
    of JSON and TOML, the checksums and the signatures;
  - `unnamed`: the constants to which the compiler gives no name of their own, and the gaps between
    the pieces;
  - `memory`: the RAM that the firmware's layout sets aside, for the stack, the heap, the program and
    its retained data, whether it is a section, the variable that is the heap, or a region that the
    linker script names by its symbols alone. Specification 34 D.2 and D.6 hold its rules, so it has no
    limit here.
- **Whose a piece is.** The map names each piece of the firmware by its symbol. A piece belongs to
  the part of the first crate in that name that is not Rust's own library, so a function that Rust's
  library writes for a type of truST's counts for that type's part. A table beside the reader
  assigns the crates and, within truST's, the modules. A module of truST that the table does not
  assign fails the report: whoever adds code says which part it is.
- **Flash and RAM.** Flash is what the image holds, RAM what a piece takes of the chip's RAM. Code
  that runs in RAM and a variable's initial value lie in both and count in both.
- **The limits** are `[firmware.sizes]` of the chip file (specification 34 Appendix H). Besides a
  part that takes more than its limit, the build refuses one without limits, and limits of a part
  that the firmware no longer has. It names all of them at once. A firmware built for a bench, with
  its bench features, is reported and not held to them.
- **Where the report is.** `xtask portability build-firmware` prints it and writes it into its
  `build.json`, which CI keeps with the firmware.

**RC-61. Every program's size by library.** The build divides the bytes of its image among their
owners, in `build/build.json` (specification 11 §6.8.1d) and in what `trust-runtime build` prints.
The parts add up to the image's size:
- **the project:** its Structured Text and its Rust crate;
- **each library** by its name: its Structured Text and its Rust crate. A driver that is library code
  (RC-31) is such a library;
- **`trust`:** truST's standard functions and blocks, and the code that the build writes around the
  program's own, such as its entry points;
- **`crates`:** Rust's own library and the crates of others;
- **`constants`:** the read-only data and the gaps between the functions, to which the compiler gives
  no name of an owner;
- **`starting_values`:** the values with which the program's variables start;
- **`tables`:** what the image says of itself: the names and types of its variables, the places of its
  statements, the texts of its sources when it holds them, and its signature.

A function is the part of whoever wrote it: Structured Text goes by the file that declares it, Rust
code by the first crate in its name that is not Rust's own. When the crates of two libraries, or of a
library and the project, have one name in Rust, one line names both, such as `Comm and Radio`. The compiler may put a small function
into its caller, and it counts for the caller then. So the exact cost of a library is the difference
between two images. From step 3 on, CI reports these, and a library's cost is seen on every change:
- a program without Comm;
- a program with `Comm.Link` alone;
- a program with a TCP client alone;
- a program with SysSocket;
- the examples.

**A program that is too large.** A chip keeps the installed program, its image with its deployment
record, in a program slot, whose size the chip file gives (specification 34 Appendix H). The build
refuses a program that fits the slot of no chip of its target, with both sizes and the parts, the
largest first. The device checks it again, as it checks the needs (RC-43). A computer has no slot.

**RC-62. Where a module runs on a chip.** A module runs as specification 44 §10.3 says today: whole,
in the program region, or from its slot when the region has no room for it. Splitting a module, its
scan code in the region and its library code in the slot, is a separate decision. It would need its
own specification of the separate code regions, the calls between them and online change, and the
scans' times measured on the chip.

**RC-64. What a program for a computer holds beside its code.** The programs that a release ships
carry no more than they use:
- **No symbol names.** The release profile strips them on Linux and macOS; a Windows program has them
  in a file of its own, which is not shipped. A panic's message names its file and line without them;
  only the function names of a backtrace need them, which `RUST_BACKTRACE` asks for.
  Whoever needs those builds the release's tag with `CARGO_PROFILE_RELEASE_STRIP=none`.
- **The web pages' scripts and style sheets compressed.** The build compresses each with gzip. The
  web server sends it so, with `Content-Encoding: gzip`, to a client whose `Accept-Encoding` takes
  gzip (RFC 9110 §12.5.3), and sends the text itself to one whose does not, or that sends no such
  field. Fonts are compressed already.

With both, 0.48.0's `trust-runtime` for 64-bit ARM Linux takes about 65 MB in place of 82 MB: its
symbol names took 11.7 MB, and its scripts and style sheets take 1.7 MB in place of 6.7 MB.

**RC-63. The starting point**, measured on 18 December 2026 from the ESP32-C6 linker maps:
- on `main`'s firmware: the MQTT driver about 43 KB, the Modbus driver about 25 KB, the CAN driver
  about 8 KB;
- on the chip-sockets branch, which was not merged:
  - the socket blocks' code about 45 KB, of which the diagnosis is about 4 KB;
  - the chip network's code for them about 24 KB, which mostly stays as `net`.

## 10. Order

Each step is its own pull requests. Each starts with its specification text, which Codex reviews
before the code, and each has its tests and its size report.
1. **This specification,** with the notes in the specifications it changes (§11).
2. **The kernel's interface, version 11,** proven with a test library. Its binary contract goes into
   specification 44 first (RC-10). It brings:
   - the operation, the exchange and the lifecycle entries;
   - the communication scheduler;
   - the exchange interface and the handle registry;
   - the needs, and deployment record version 5;
   - the components a runtime declares, and the checks.
3. **Comm's sockets as library code, on computers,** with `net` for computers. The TCP client comes
   first, then the server, then UDP, with SysSocket's mapping. The runtime's socket engine is
   deleted.
4. **Comm's sockets on the ESP32-C6,** with `net` on its network (`trust-platform-net`). The
   chip-sockets branch's network parts carry over; its socket engine does not.
5. **The drivers' contract** (RC-31), which Codex reviews before any driver moves.
6. **S7 and EtherNet/IP** under it, their blocks and their cyclic drivers together, with their
   traffic framing and diagnosis.
7. **MQTT, Modbus TCP and CAN** under it, with `serial` and `can`. The two implementations of each
   become one.
8. **The `ethercat` driver,** and the OPC UA and ADS clients.
9. **The small runtime** (RC-45).

The size reports of §9 start with step 2.

## 11. Changes to other specifications

This step adds a note to each section that a later step rewrites. The note names this specification
and that step, so that no specification contradicts this one until the step lands:
- **11 §6.5:** the drivers, except the board I/O, `simulated` and `loopback` (steps 5 to 8).
- **11, the runtime device capabilities contract:** `components` (step 2, written).
- **32:** the MQTT driver (step 7).
- **34:**
  - §3.3 names this specification, and the table above it loses the parts that steps 3 to 8 move;
  - ARCH-14, Appendix H.3 with RC-41's catalogue (Bluetooth under `discovery`), and §5.1.1's
    section 11 with admission step 5: the needs and their checks (step 2, written).
- **42 §4:** `Comm.Link` stays the core's, and its commands reach the drivers (step 5).
- **44:** §5, §5.4 and §8.2, interface version 11 (step 2); §5.15 and §10.2 step 5, the needs
  (step 2, written).
- **48:** RU-06, RU-41 to RU-44, RU-79 and RU-90 to RU-92, the libraries' crates, their sources and
  their lock; RU-93 to RU-97, library code in Rust (step 2, written), of which `stage` (RU-95) and the
  test kernel (RU-97) come with step 3.
- **49:**
  - the status's "The runtime" bullet, §2 item 2 and §10 items 1 and 2 (steps 3 and 4);
  - §14, SysSocket's mapping (step 3).
- **50 and 51:** their blocks, their cyclic drivers, their traffic and their diagnosis (step 6).

## 12. Decisions taken under the owner's delegation

In plain words, for the owner to read and object to:
1. **The blocks' network work still runs outside the scans,** on the runtime's communication worker
   (on a chip, in its network poll), and meets the blocks at the same moment as today. Their
   timing does not change, and a scan never waits for the network.
2. **Record and replay do not change:** the runtime still records what goes into the blocks.
3. **Security stays in the runtime.** Every connection carries the permission it was opened under,
   which the runtime checks. A program's sockets follow `[runtime.sockets]`, and a driver reaches
   only what its configuration names. Credentials and TLS stay in the runtime.
4. **Texts travel with their code.** A block's error texts and the diagnosis of its links come with
   its library.
5. **The released runtime for each platform still holds everything that platform can hold.** A
   smaller runtime is an explicit product build that says what it holds.
6. **A project that needs what a runtime does not implement is refused,** at the build and at the
   download, naming what is missing and which runtimes have it. A network that is merely absent or
   down is not refused: an absent network gives `NoNetwork`, and a lost connection gives the causes,
   retries and timeouts it gives today.
7. **The drivers move only under their own contract,** which says how safe states, Identify and
   sizing at load work, and which is reviewed first. Then a new driver kind needs a build, and a
   changed setting does not.
8. **Shared stacks stay in the runtime,** as the OPC UA stack does for its server and client, and the
   client on top is library code.
9. **One driver serves every runtime.** Where a chip lacks something today, such as MQTT over TLS on
   the C6, the owner gets the measured cost and decides on the hardware.
10. **`Comm.Link` stays in the runtime.** It shows the runtime's own links and switches its drivers,
    as a PLC's built-in diagnostic instructions do.
11. **An online change keeps the blocks' connections,** as today. If a library update changes the
    form of the state it keeps for its connections and brings no conversion, the online change is
    refused, naming the block family, and the running program and its connections carry on
    untouched. The operator then installs the update with a stop and a start.
12. **A fault in library code stops the program like any program fault.** It takes effect at the
    next cycle boundary, or at a stop, restart or replacement that comes first, never in the middle
    of a scan. A replay shows a fault that took effect at a cycle's boundary at the same place. A
    fault at a stop, a restart, a replacement or another step of the lifecycle, such as a start, is
    reported at once, at that step. A fault while an online change is prepared only refuses that
    change.
13. **A library's Rust code is part of the library,** as its Structured Text is: its crate lies in
    the library's folder, with its lock and the sources of what it uses, and a project pins it as
    it pins the library today. So a build of the same project gives the same library code, and a
    fix to a library reaches a project when the project updates that library, as a vendor's library
    manager updates a library reference. A truST release changes only the SDK and the kernel under
    it.
14. **A library's crate is built by every release that its `trust-plc` requirement accepts,** such
    as every 0.46 release for `"0.46"`, so a patch release breaks no library.
15. **When two libraries' locks disagree on a version,** the build refuses and names the crate, and
    the project settles it with its own crate's lock, as a Rust workspace does.
16. **Library code is written in safe Rust with the SDK of Rust POUs.** Each block family is one
    type with one method for each of the kernel's calls, and the build checks the members its code
    reads and writes against the library's Structured Text. A library whose code and declarations
    disagree is refused at the build, not found at run time.
17. **The image's signed needs are what its code calls,** the system families, so that no path can
    run the code on a runtime that lacks them. What the configuration needs, its board I/O and its
    services, is worked out from the configuration that the runtime loads, at each admission, so it
    can never disagree with that configuration.
18. **A service that the configuration switches on is a need.** A program that enables debugging or
    a flight recorder is refused, with the reason, by a runtime without them, instead of running
    without what its project asks for.

## Appendix A — Codex's first review and where it is settled

Codex reviewed the first text on 18 December 2026 and reported 15 findings, 7 of them blockers.

| # | Finding | Settled in |
|---|---|---|
| 1 | Closing every handle at a stop breaks safe states | RC-24: only the program's own sockets close. RC-31: the drivers' lifecycle and safe states. |
| 2 | Steps at the scan's rate cannot keep asynchronous communication | RC-21: the operation runs on the communication scheduler, outside the scans. RC-12: the transport rules. |
| 3 | One socket list for every driver changes their permissions | RC-13: each connection carries its policy. |
| 4 | State sized at build conflicts with settings changed at load | RC-22 and RC-31: a driver's sizing at load. |
| 5 | Replacing the capability bits loses the wall-clock check | RC-42: the bits stay, and the requirements are added beside them. |
| 6 | A module cannot be split between RAM and flash | RC-62: whole-module placement stays. A split is a separate decision. |
| 7 | Recording external results alone does not give an exact replay | RC-23 and RC-50: the kernel records the exchange's writes, as today. |
| 8 | Interface version 11 lacks a binary contract | RC-10: step 2 writes it into specification 44 first. |
| 9 | No build path for library code in a project without a crate | RC-20 |
| 10 | The instance table needs checked access and a fixed order | RC-23 |
| 11 | A socket handle cannot move like a variable at an online change | RC-24 |
| 12 | `Comm.Link` needs commands and a place in the cycle | RC-06: it stays the core's. RC-21: the phases keep their order. RC-31: commands to the drivers. |
| 13 | The trace format would change | RC-50: it does not change. |
| 14 | The catalogue mixes contents, facilities and configuration | RC-40 to RC-45 and RC-18 |
| 15 | The split misses services, drivers and diagnosis | RC-05, RC-06, RC-26 and RC-32 |

Codex's second round, on the rewritten text, found 4 of the 15 findings still open and 6 new ones (4
blockers in all).

| # | Finding | Settled in |
|---|---|---|
| 1 | S7's and EtherNet/IP's cyclic drivers moved before the drivers' contract | §10: the contract is step 5, and S7 and EtherNet/IP follow it as step 6 |
| 9 | No Cargo lock for a project without a crate | RC-20, Locks; specification 48 RU-06, RU-43 and RU-79 in step 2 |
| 11 | A library's state across library versions | RC-24: the state's version, its conversion, or a refused change |
| 14 | Board I/O missing from the needs | RC-42 |
| 16 | Nothing wakes the operation for new work | RC-21, Waking the operation |
| 17 | `net` cannot run the diagnosis | RC-12: the diagnosis's functions |
| 18 | A library fault cannot be replayed by writes alone | RC-21, Faults; RC-50 |
| 19 | Links and events published outside the exchange | RC-27, and RC-14 to RC-16 |
| 20 | `NoNetwork` overrode the existing causes | RC-18, RC-43 |
| 21 | Recording every write changes the trace | RC-23, Records |

Codex's third round found one of round 2's findings still open and two new ones (2 blockers).

| # | Finding | Settled in |
|---|---|---|
| 20 | Decision 6 still gave `NoNetwork` for a lost connection | §12 decision 6 |
| 22 | A refused online change could stop the running program | RC-24: conversion in staged storage, refusal leaves the program running; §12 decision 11 |
| 23 | A fault in the lifecycle can have no next exchange | RC-21, Faults; RC-50; §12 decision 12 |

Codex's fourth round found no blockers: one wording of round 3's finding 23 and four notes in other
specifications.

| # | Finding | Settled in |
|---|---|---|
| 23 | Decision 12 promised a replay of every library fault | §12 decision 12 |
| 24 | The note in specification 11 §6.5 named too few steps and every driver | that note; §11 |
| 25 | The note on ARCH-14 adopted the new components at once | that note: step 2 |
| 26 | The note on specification 34 §3.3 moved the drivers at once | that note: steps 3 to 8, and the table holds until then |
| 27 | The note in specification 48 contradicted RU-06 | that note: step 2 rewrites RU-06, RU-43 and RU-79 |
