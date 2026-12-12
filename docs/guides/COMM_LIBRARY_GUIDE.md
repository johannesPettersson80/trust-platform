# Comm Library Guide

The Comm library gives the program and the HMI the state of every communication link the runtime
runs: an `io.toml` driver (Modbus TCP, MQTT, EtherCAT, GPIO, simulated, loopback), an ADS client
connection or an OPC UA client connection. The program declares a `Link` block naming its link;
the runtime fills the block's outputs at the start of every scan. The program uses them to stop
equipment safely when a link fails, and the operator opens the link faceplate to see which link
failed, since when and why. The contract is specification 42,
`docs/specs/42-communication-links.md`.

The library also gives the program TCP connections of its own: `TcpClient` connects to a device or
a server and exchanges bytes with it (see [TCP Client](#tcp-client); specification 49,
`docs/specs/49-tcp-and-udp.md`).

## Package Setup

```toml
[project]
include_paths = ["src"]

[dependencies]
Alarm = { path = "../../libraries/alarm", version = "0.1.0" }
Comm = { path = "../../libraries/comm", version = "0.1.0" }
```

The block's alarm comes from the Alarm library, so a project adds both. The program writes
`USING Comm;`.

## Design Rules

- One `Link` per link, called once per scan with the link's `Name`.
- The runtime writes the outputs at the start of each scan, after the inputs are read and before
  the program runs. The program reads them and never writes them.
- A block first called with its `Name` in one scan is filled from the next scan; until then it
  reads `Unknown`.
- The program decides what a failed link means for the process (interlocks, safe state, holding
  the last value); the block's alarm tells the operator.

## Link Names

A link's name is the identity Devices & Connections uses:

| Link | Name |
| --- | --- |
| an `io.toml` driver | `<protocol>:<position>`, its position in `io.toml` from 0: `modbus_tcp:0`, `mqtt:1`, `ethercat:0`, `gpio:0`, `simulated:0`, `loopback:0` |
| an ADS client connection | `ads:<connection>`, for example `ads:line` |
| an OPC UA client connection | `opcua_client:<connection>`, for example `opcua_client:plant` |
| a `TcpClient` of the program | `tcp:<instance path>`, for example `tcp:P1.Scale` ([TCP Client](#tcp-client)) |

## Blocks

| Block | Use | Faceplate | Symbol |
| --- | --- | --- | --- |
| `Link` | the state of one link, filled by the runtime, with its alarm | link | network-link |
| `TcpClient` | a TCP connection of the program's own, to a host and a port | none | none |

## Common Types

`LinkState`:

| State | Meaning |
| --- | --- |
| `Unknown` | the runtime runs no link of that name, or has not read it yet |
| `Connecting` | the link is being established |
| `Connected` | data is exchanged |
| `Degraded` | data is exchanged with problems, for example stale or bad values |
| `Failed` | no data is exchanged |
| `Disabled` | the link is configured but switched off |

A driver is `Connected` while healthy, `Degraded` while degraded and `Failed` while faulted, with
the driver's error text. An ADS or OPC UA client connection is `Degraded` while any of its points
is degraded, and `Failed` while it reconnects or has faulted.

## Interface Summary

```st
Link   Name, AlarmDelay (10 s), Enable (TRUE), Test, Reset
       -> State, Connected, Disabled, Known, StateTime, LastGoodAge, LastError,
          Exchanges, Failures, ResponseTime, TestResult, Detail; alarm LinkFailed
```

- `State` is the link's state, a `LinkState`.
- `Connected` is TRUE while data is exchanged: `Connected` or `Degraded`.
- `Disabled` is TRUE while the link is switched off on purpose, by `Enable` or in its
  configuration.
- `Known` is FALSE when the runtime runs no link of that name; `LastError` then says so.
- `StateTime` is how long the link has been in its state; `LastGoodAge` how long ago data was last
  exchanged, 0 while it is.
- `LastError` keeps the latest error after the link recovers.
- `LinkFailed` is a Medium alarm, "`<Name>` failed", raised when no data has been exchanged for
  `AlarmDelay`: the link failed, its name is unknown to the runtime, or it never finished
  connecting. A link switched off on purpose (`Disabled`) raises none; `LastError` tells the
  causes apart.
- `Enable` FALSE switches an `io.toml` driver's link off from the next scan: the runtime neither
  reads nor writes the driver, so the program keeps the last input values and the device the last
  outputs. The link reads `Disabled` and raises no alarm. One block with `Enable` FALSE is
  enough. ADS and OPC UA client connections are switched in their configuration; `Enable` does
  not reach them.
- A rising edge of `Test` reads the driver once into a spare image, which the program does not
  see, and writes the outcome to `TestResult`: "answered in 12 ms", or the error. A client
  connection is not tested this way, and `TestResult` says so.
- `Exchanges` counts the scans in which data was exchanged, `Failures` the scans in which the link
  was `Failed`. A rising edge of `Reset` sets both to 0 for every block of the link.
- `ResponseTime` is how long an `io.toml` driver's last read and write took; 0 for a client
  connection, which exchanges in the background.
- `Detail` is the protocol's own state in its words: a Modbus TCP server and unit and its last
  exception reply, an MQTT broker and session, what EtherCAT discovery found, a GPIO chip and its
  lines; an ADS client connection's summary or an OPC UA client connection's session detail.
  Empty when the protocol reports none.
- An input the program's call passes is the program's each scan; the faceplate's switches work on
  the inputs the call leaves out.

## Operating From The HMI

Place the `network-link` symbol, bind its `connected` to the block's `Connected` and its
`out-of-service` to `Disabled`, and give it `[object.click] faceplate = "link"`. A link switched
off on purpose then reads Off, out of service, not lost. The link faceplate shows the link's name, its state and how
long it has been in it, whether data is exchanged and when it last was, its latest error, its
exchanges, failures and response time, its protocol's own state, and its alarm. For engineers it has **Link on**
(`Enable`), **Test link** (`Test`, with `TestResult` under it) and **Reset counters** (`Reset`);
only an engineer may use them. Everything else on it is the runtime's.

The runtime writes them only within its write policy (`[[runtime.web.hmi.write]]` in
`runtime.toml`), for example:

```toml
[[runtime.web.hmi.write]]
path = "Main.RemoteIo.Enable"
role = "engineer"

[[runtime.web.hmi.write]]
path = "Main.RemoteIo.Test"
role = "engineer"

[[runtime.web.hmi.write]]
path = "Main.RemoteIo.Reset"
role = "engineer"
```

## TCP Client

`TcpClient` opens a TCP connection of the program's own, to a device or a server that speaks its
protocol over TCP, and exchanges bytes with it. The runtime connects, sends and receives on a
network thread of its own, so a scan never waits for the network.

The runtime connects only where `runtime.toml` allows it. `[runtime.sockets]` lists each host and
port, a network as `<address>/<prefix>:<port>`, or a name:

```toml
[runtime.sockets]
connect = ["10.0.1.7:4001", "10.0.2.0/24:502", "plc7.plant.local:48898"]
```

A block whose `Host` and `Port` the list does not allow fails with `NotAllowed`, and its
`LastError` names the entry to add. An Admin can change the list while the program runs, with
`ctl config-set sockets.connect` and the whole list, as the `runtime.toml` reference shows under
`[runtime.sockets]`; the block's next attempt reads it.

| Member | Kind | Meaning |
| --- | --- | --- |
| `Enable` | input | holds the connection while TRUE; FALSE closes it |
| `Host` | input | the peer's IPv4 address or name |
| `Port` | input | the peer's port |
| `Timeout` | input | how long an attempt to connect may take, `T#5s` by default |
| `RetryTime` | input | how long the block waits after a failed attempt or a lost connection, `T#5s` by default |
| `KeepAlive` | input | how long a connection may carry nothing before it is probed, `T#30s` by default; `T#0s` sends no probes |
| `TxLength` | input | how many bytes of `TxBuffer` a send sends, from its first element |
| `Send` | input | a rising edge starts a send |
| `RxBuffer` | in-out | the `ARRAY[*] OF BYTE` the received bytes are written into |
| `TxBuffer` | in-out | the `ARRAY[*] OF BYTE` a send's bytes come from |
| `Connected` | output | the connection is open |
| `Received` | output | how many bytes the latest write put into `RxBuffer`, from its first element |
| `Busy` | output | a send is in progress, from the call that saw the rising edge of `Send` |
| `Done` | output | the send finished, for one scan |
| `Error` | output | the latest attempt, send or connection failed |
| `ErrorID` | output | why, as a `SocketError` |
| `LastError` | output | why, in words: the peer, the protocol of a well-known port and the operating system's code |
| `State` | output | `Disabled`, `Connecting`, `Connected`, or `Failed` until it connects again |

How the block works:

- The runtime acts on the inputs as the block's last call left them. It writes the outputs and
  `RxBuffer` at the start of a scan, and only once the program has called the block since the
  last write, so no byte is written over before the program has seen it. A block the program does
  not call keeps its connection, and the bytes that arrive wait.
- A port nothing listens on gives `Refused`. Windows reports that refusal only after about 2 s,
  because it tries again itself, so on Windows a `Timeout` shorter than that gives `NoAnswer`.
- `Received` counts the bytes of the latest write only, so a program that keeps them copies them
  before the next scan. A message longer than `RxBuffer` arrives over several scans.
- One send at a time: a rising edge of `Send` while `Busy` fails with `SendBusy`.
- A dead connection shows within `KeepAlive` plus 15 s, 45 s by default. A connection that has
  carried nothing for `KeepAlive` is probed every 5 s; when the peer has answered nothing three
  times, or has acknowledged no sent byte for that long, the connection is lost with
  `PeerSilent`, and the block connects again after `RetryTime`. `KeepAlive` counts in whole
  seconds, rounded up, and a changed `KeepAlive` applies from the next connection.
- `RxBuffer` and `TxBuffer` are variables that keep their values between the scans: variables of
  a program, of a function block instance or of a global list. A `VAR_TEMP` given as a buffer
  faults the program at the call.

`SocketError`, the causes in `ErrorID`:

| Cause | Value | What to check |
| --- | --- | --- |
| `None` | 0 | |
| `NotAllowed` | 1 | the entry of `[runtime.sockets]` that `LastError` names |
| `CannotResolve` | 2 | the name's spelling; the computer's DNS servers |
| `Refused` | 3 | nothing listens on that port: whether the device's server is on, and the port |
| `NoAnswer` | 4 | whether the host is on and the address right; a firewall that drops the connection |
| `Unreachable` | 5 | the computer's network: the cable, the address and mask, the gateway |
| `ClosedByPeer` | 6 | the peer's log: its limit of connections, an idle timeout |
| `ConnectionLost` | 7 | the peer, or a device between, reset the connection |
| `PeerSilent` | 8 | the cable, a switch or the peer went down; `LastError` gives how long the peer answered nothing |
| `SendBusy` | 11 | the program waits for `Done` before the next rising edge of `Send` |
| `NotConnected` | 12 | the program sends only while `Connected` |
| `TxLengthTooLarge` | 13 | `TxLength`, or the size of `TxBuffer` |
| `Aborted` | 15 | the program waits for `Done` or `Error` before it switches the block off or changes its address |
| `NoBuffer` | 16 | buffers that keep their values between the scans |
| `Other` | 19 | the operating system's reason, which `LastError` gives |

The TCP client gives none of the other values, `PortInUse`, `PortDenied`, `DatagramTooLarge`,
`NoFreeSocket` and `NoNetwork`; specification 49 §7 lists them all.

An engineer who knows the brands' blocks finds their job in `TcpClient`: Siemens `TCON` (active)
with `TSEND` and `TRCV`, CODESYS `TCP_Client` with `TCP_Write` and `TCP_Read`, and TwinCAT
`FB_SocketConnect` with `FB_SocketSend` and `FB_SocketReceive`. One block holds the connection,
sends and receives, so no connection handle passes from block to block.

A weighing station asks a scale for its weight when the operator presses `Weigh`, and keeps the
scale's reply. `runtime.toml` allows the scale with `connect = ["10.0.1.7:4001"]`:

```iecst
USING Comm;

PROGRAM Weighing
VAR
    Scale : TcpClient;
    ScaleLink : Link;
    Weigh : BOOL;
    Request : ARRAY[0..2] OF BYTE := [16#53, 16#0D, 16#0A];
    Reply : ARRAY[0..31] OF BYTE;
    ReplyLength : UDINT;
    Fault : STRING[120];
END_VAR
    Scale(Enable := TRUE, Host := '10.0.1.7', Port := 4001, TxLength := 3, Send := Weigh,
          RxBuffer := Reply, TxBuffer := Request);
    IF Scale.Received > 0 THEN
        ReplyLength := Scale.Received;
    END_IF;
    IF Scale.Error THEN
        Fault := Scale.LastError;
    END_IF;
    ScaleLink(Name := 'tcp:P1.Scale', AlarmDelay := T#30s);
END_PROGRAM
```

Each client is a link named `tcp:` and its instance path: `tcp:P1.Scale` when the configuration
runs `Weighing` as `P1`. The runtime keeps the link's history in its event store, which
`trust-runtime ctl events` prints:

- `connected`: a connection opened, with the local and the peer's address and port; after
  failures also `attempts`, how many failed, and `down_ms`, how long the link was down;
- `closed`: a connection ended, with its cause, how long it was open, and the bytes each way. The
  cause is `None` when the program closed it: `Enable` went FALSE, the address changed, the
  program stopped or restarted, or an online change removed the block;
- `failed`: the first failed attempt, and each change of its cause, with `attempts`.

A link records each kind at once. For a minute after it, the link counts further events of that
kind, then records the last of them with how many came as `repeats` and waits twice as long, up to
an hour, so a connection that keeps failing never crowds the faults out of the store. A stop, a
restart or an online change records what the link counted at once. A scale that was off for a
night leaves `closed` (`PeerSilent`), `failed` (`NoAnswer`) and, in the morning:

```json
{"type": "socket", "link": "tcp:P1.Scale", "event": "connected", "local": "10.0.1.2:50312",
 "peer": "10.0.1.7:4001", "attempts": 3599, "down_ms": 36000000, "time_ns": 39600000000000}
```

A `Link` that names the client shows it like any other link: `State` is `Connecting`,
`Connected`, `Failed` or `Disabled`, with `LastError`, the counters and the alarm, which the
station's `ScaleLink` raises when the scale is unreachable for 30 s. `Detail` sums the link up:
`10.0.1.7:4001, open 2 h 13 min, 1.2 MB in, 380 kB out` while it is connected, and
`10.0.1.7:4001, attempt 37, next in 4 s` while it fails, the attempts counted since the scale was
last connected. The link's `Enable` and `Test` do not reach the client, whose own `Enable`
switches it.

A cycle trace (the operator's guide *Cycle Traces After A Fault*) keeps what the runtime wrote into
a client before each scan: the bytes it received, by the variable its `RxBuffer` names, such as
`P1.Rx` or `P1.Frame.Data`, and each output whose value changed. A replay on the engineering
computer writes them back in the same cycles, so the program gets the same bytes in the same scans,
and the client connects to nothing. The trace keeps the outputs of the `Comm.Link` blocks the same
way, so a replayed program sees each link as it was on the machine.

## Examples

A transfer pump stops when the link to its remote I/O fails:

```iecst
USING Comm;

PROGRAM Transfer
VAR
    RemoteIo : Link;
    StartRequest : BOOL;
    PumpRun : BOOL;
END_VAR
    RemoteIo(Name := 'modbus_tcp:0', AlarmDelay := T#5s);
    PumpRun := StartRequest AND RemoteIo.Connected;
END_PROGRAM
```

A line that keeps the last good value of a remote measurement while its OPC UA link is down, and
says how old it is:

```iecst
USING Comm;

PROGRAM Line
VAR
    Plant : Link;
    RemoteFlow : LREAL;
    Flow : LREAL;
    FlowAge : TIME;
END_VAR
    Plant(Name := 'opcua_client:plant');
    IF Plant.State = LinkState#Connected THEN
        Flow := RemoteFlow;
    END_IF;
    FlowAge := Plant.LastGoodAge;
END_PROGRAM
```

A remote I/O station is taken off its link while it is serviced, with no alarm, and tested before
it goes back:

```iecst
USING Comm;

PROGRAM Station
VAR
    RemoteIo : Link;
    Servicing : BOOL;
    TestRequest : BOOL;
    Answer : STRING[120];
END_VAR
    RemoteIo(Name := 'modbus_tcp:0', Enable := NOT Servicing, Test := TestRequest);
    Answer := RemoteIo.TestResult;
END_PROGRAM
```

## Validation

```bash
cargo test -p trust-runtime --test comm_links
cargo test -p trust-runtime --test comm_link_actions
cargo test -p trust-runtime --test comm_faceplates
cargo test -p trust-runtime --test comm_guide
cargo test -p trust-runtime --test tcp_client
cargo test -p trust-runtime --lib link_subsystem
```

`comm_links` drives a link through its states and checks an unknown name, a disabled driver and
the alarm; `comm_link_actions` switches a driver's link off and on, tests it and checks its
counters, their reset and its response time against a simulated device; `comm_faceplates` checks the pair and the faceplate against the library; `comm_guide`
compiles and runs every example of this guide; `tcp_client` runs the TCP client against servers
the test starts (the exchange, the sends and their refusals, each cause, the retry, and this
guide's weighing example); the unit tests map every state of ADS and OPC UA client connections.
