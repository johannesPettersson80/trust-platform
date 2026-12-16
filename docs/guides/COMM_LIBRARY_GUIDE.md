# Comm Library Guide

The Comm library gives the program and the HMI the state of every communication link the runtime
runs: an `io.toml` driver (Modbus TCP, MQTT, EtherCAT, GPIO, simulated, loopback), an ADS client
connection or an OPC UA client connection. The program declares a `Link` block naming its link;
the runtime fills the block's outputs at the start of every scan. The program uses them to stop
equipment safely when a link fails, and the operator opens the link faceplate to see which link
failed, since when and why. The contract is specification 42,
`docs/specs/42-communication-links.md`.

The library also gives the program TCP and UDP sockets of its own: `TcpClient` connects to a device
or a server and exchanges bytes with it, `TcpServer` serves the devices and computers that connect
to the program, and `UdpSocket` exchanges datagrams with the hosts on a network (see
[TCP Client](#tcp-client), [TCP Server](#tcp-server) and [UDP Socket](#udp-socket); specification
49, `docs/specs/49-tcp-and-udp.md`).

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
| a `TcpServer` of the program | `tcp_server:<instance path>`, for example `tcp_server:P2.Scanner` ([TCP Server](#tcp-server)) |
| a `UdpSocket` of the program | `udp:<instance path>`, for example `udp:P1.Transmitter` ([UDP Socket](#udp-socket)) |

## Blocks

| Block | Use | Faceplate | Symbol |
| --- | --- | --- | --- |
| `Link` | the state of one link, filled by the runtime, with its alarm | link | network-link |
| `TcpClient` | a TCP connection of the program's own, to a host and a port | none | none |
| `TcpServer` | serves one client at a time on a local port | none | none |
| `UdpSocket` | sends and receives UDP datagrams on a local port | none | none |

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

A TCP client on a computer gives none of the other values: `PortInUse` and `PortDenied` are a
server's ([TCP Server](#tcp-server)), `DatagramTooLarge` is UDP's, and `NoFreeSocket` and
`NoNetwork` are a chip's, whose client gives them too; specification 49 §7 lists them all.

An ESP32-C6 runs `TcpClient`, `TcpServer` and `UdpSocket` over its Wi-Fi network with the same
lists, texts, events, counters and keep-alive. It has four sockets for them, moves at most 2 KiB
each way between two scans and keeps each block's newest 512 bytes of traffic in at most 8 pieces
(specification 49 §10 item 2; section 8 of the ESP32-C6 getting-started page). An STM32U5A9 has no
network, so its blocks report `NoNetwork`.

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
- `failed`: the first failed attempt, and each change of its cause, with `attempts`. When `Host`
  is a name, `address` gives the address the name resolved to and the port, that the attempt tried
  last.

A link records each kind at once. For a minute after it, the link counts further events of that
kind, then records the last of them with how many came as `repeats` and waits twice as long, up to
an hour, so a connection that keeps failing never crowds the faults out of the store. A stop, a
restart or an online change records what the link counted at once. A scale that was off for a
night leaves `closed` (`PeerSilent`), `failed` (`NoAnswer`) and, in the morning:

```json
{"type": "socket", "link": "tcp:P1.Scale", "event": "connected", "local": "10.0.1.2:50312",
 "peer": "10.0.1.7:4001", "attempts": 3599, "down_ms": 36000000, "time_ns": 39600000000000}
```

Each client also keeps its latest traffic: the bytes each way, in the pieces the runtime read and
wrote, each with its time in UTC, its direction and its cycle (the number of the scan that read or
wrote it), and the connection's events in their place among them. The traffic holds each opening
and end of a connection, even those the store counts, so a device that connects for each request
shows each request between its own `connected` and `closed`; failed attempts stay as the store
records them, so a night of retries does not push the fault's bytes out. A computer keeps the
newest 64 KiB and 4,096 pieces of each block, and the traffic stays after the program stops, so the
bytes of a fault are there when you look, without a capture set up beforehand.
`trust-runtime ctl traffic` prints it. The station of the example project
`examples/communication/tcp_client` asks its scale with `W` and the line's end, and its traffic
began:

```text
$ trust-runtime ctl traffic tcp:Station.Scale
2 2026-12-13T11:11:09.770683Z {"attempts":1,"error":"Refused","event":"failed","link":"tcp:Station.Scale","peer":"127.0.0.1:4001","text":"connection refused by 127.0.0.1:4001 (os error 111)"}
4 2026-12-13T11:11:11.771377Z {"attempts":1,"down_ms":2100,"event":"connected","link":"tcp:Station.Scale","local":"127.0.0.1:50168","peer":"127.0.0.1:4001"}
6 2026-12-13T11:11:12.970145Z cycle 33 out 3 57 0d 0a |W..|
8 2026-12-13T11:11:13.269903Z cycle 36 in 9 2b 30 30 30 30 2e 30 30 30 |+0000.000|
10 2026-12-13T11:11:14.069902Z cycle 44 in 5 20 6b 67 0d 0a | kg..|
```

Each line gives the piece's number, its time, its cycle, `in` or `out`, its length, and its bytes in
hexadecimal and as text, a byte outside printable ASCII as `.`; an event's line gives its number,
its time and its members. The reply came in two pieces, `+0000.000` and ` kg` with the line's end: TCP
carries a stream, not messages, and the station collects the reading from it. One count numbers
the pieces of every block, so a block's numbers skip those of the others. The traffic may hold
passwords that a protocol sends, so only the Engineer role reads it (`comm.traffic`), and the
runtime keeps it in memory only. The bytes a program receives are also in its buffers, which every
client that reads variables reads, and in the cycle traces that record them.

With `--pcapng`, the command saves the traffic as a pcapng file for Wireshark. The runtime sees
bytes, not the network's packets, so it rebuilds each piece as the TCP segment that carried it
between the two ends of its connection, numbered by the bytes each way; Wireshark then reassembles
the stream and decodes the protocol in it. Each event becomes the packets that show it, with its
members as the comment of the first: the refused attempt is a SYN and the scale's RST, from address
0.0.0.0 and port 0 because the record of an attempt does not give the station's end, and an attempt
to a host given by its name shows at the address the name resolved to; the opening is the
handshake; and the stop's close is a FIN from the station. The same run, saved after the program
stopped and read with Wireshark's `tshark`:

```text
$ trust-runtime ctl traffic tcp:Station.Scale --pcapng scale.pcapng
saved the traffic of tcp:Station.Scale to scale.pcapng, 2876 bytes
$ tshark -r scale.pcapng -t ud
    1 2026-12-13 11:11:09.770683      0.0.0.0 → 127.0.0.1    TCP 40 0 → 4001 [SYN] Seq=0 Win=65535 Len=0
    2 2026-12-13 11:11:09.770683    127.0.0.1 → 0.0.0.0      TCP 40 4001 → 0 [RST, ACK] Seq=1 Ack=1 Win=65535 Len=0
    3 2026-12-13 11:11:11.771377    127.0.0.1 → 127.0.0.1    TCP 40 50168 → 4001 [SYN] Seq=0 Win=65535 Len=0
    4 2026-12-13 11:11:11.771377    127.0.0.1 → 127.0.0.1    TCP 40 4001 → 50168 [SYN, ACK] Seq=0 Ack=1 Win=65535 Len=0
    5 2026-12-13 11:11:11.771377    127.0.0.1 → 127.0.0.1    TCP 40 50168 → 4001 [ACK] Seq=1 Ack=1 Win=65535 Len=0
    6 2026-12-13 11:11:12.970145    127.0.0.1 → 127.0.0.1    TCP 43 50168 → 4001 [PSH, ACK] Seq=1 Ack=1 Win=65535 Len=3
    7 2026-12-13 11:11:13.269903    127.0.0.1 → 127.0.0.1    TCP 49 4001 → 50168 [PSH, ACK] Seq=1 Ack=4 Win=65535 Len=9
    8 2026-12-13 11:11:14.069902    127.0.0.1 → 127.0.0.1    TCP 45 4001 → 50168 [PSH, ACK] Seq=10 Ack=4 Win=65535 Len=5
...
   24 2026-12-13 11:11:20.573021    127.0.0.1 → 127.0.0.1    TCP 43 50168 → 4001 [PSH, ACK] Seq=19 Ack=85 Win=65535 Len=3
   25 2026-12-13 11:11:20.769645    127.0.0.1 → 127.0.0.1    TCP 40 50168 → 4001 [FIN, ACK] Seq=22 Ack=85 Win=65535 Len=0
```

The FIN follows the station's 21 bytes out and the scale's 84 bytes in, which the comment of
packet 25, the `closed` event, also counts (`"bytes_in":84,"bytes_out":21`). A capture holds the
same bytes as the traffic, so only the Engineer role takes one.

A `Link` that names the client shows it like any other link: `State` is `Connecting`,
`Connected`, `Failed` or `Disabled`, with `LastError`, the counters and the alarm, which the
station's `ScaleLink` raises when the scale is unreachable for 30 s. `Detail` sums the link up:
`10.0.1.7:4001, open 2 h 13 min, 1.2 MB in, 380 kB out` while it is connected, and
`10.0.1.7:4001, attempt 37, next in 4 s` while it fails, the attempts counted since the scale was
last connected. The link's `Enable` and `Test` do not reach the client, whose own `Enable`
switches it.

The client's link also counts what its connection did, from the program's start, and Devices &
Connections shows the counts under the client's latest error: `Connections`, the connections that
opened; `Failures`, each attempt that failed and each end of a connection that neither the program
nor the runtime made; `Bytes`, what its connections carried each way (`1.2 MB in, 380 kB out`);
and `Last in` and `Last out`, when bytes last went each way, in UTC. A scale that was away for a
night shows its night as the failures of the attempts to reach it, and the morning's connection as
one more connection. These `Failures` count failures, where a `Link`'s `Failures` output counts
the scans in which the link was `Failed`. When the program stops, the counts take in what the
connection did since the last scan, as the traffic does, and then stay until the program starts
again and they count from 0. The fleet topology gives them in the client's `live` payload
(specification 11).

When a link fails, `trust-runtime ctl diagnose` tests it step by step and names the cause in one
sentence. It takes the host and port that the client's link shows, as the last scan left them, and
gives a line per step: for a host name, the addresses it resolves to; the entry of
`[runtime.sockets]` that allows each address, or the entry to add; the address of this computer
that reaches it; a test connection to the port, which it closes at once; and the client's own
connection, with its latest error and its counters. The steps up to the test connection end within
the client's `Timeout` together, as an attempt does. The diagnosis makes no test connection to an
address that the lists do not allow, nor while the client's own connection is open, since a device
that serves one connection at a time could refuse it or drop the client's. The station of the
example, its scale switched off:

```text
$ trust-runtime ctl diagnose tcp:Station.Scale
list        ok        0 ms  allowed by "127.0.0.1:4001"
route       ok        0 ms  127.0.0.1 from 127.0.0.1
port        failed    0 ms  connection refused by 127.0.0.1:4001 (os error 111)
connection  failed    0 ms  Failed · 127.0.0.1:4001, attempt 2, next in 1 s; connection refused by 127.0.0.1:4001 (os error 111); 1 connection, 4 failures, 742 B in, 162 B out
Nothing listens on port 4001 of 127.0.0.1: the host refused the test connection in 0 ms.
```

The command ends with 1 when a step failed, so that a script can act on it. For a
`Comm.TcpServer` it gives the `listen` entry, the port and the client, and tests nothing. Only the
Engineer role diagnoses (`comm.diagnose`), since the test connection goes out on the network.

A chip gives the same answer, in the same words, from the same rules. It takes the steps between
its scans and answers when they end, within the client's `Timeout` after the wait for an attempt
that runs, and `ctl diagnose` waits up to 3 minutes for the answer. No scan waits for a diagnosis.
While one runs, the chip reads no other request from any link: a second `ctl diagnose`, or any
other request, waits and is served after the answer.

A cycle trace (the operator's guide *Cycle Traces After A Fault*) keeps what the runtime wrote into
a client or a UDP socket before each scan: the bytes it received, by the variable its `RxBuffer`
names, such as `P1.Rx` or `P1.Frame.Data`, and each output whose value changed. For a socket, those
are the bytes of the datagram it took, cut to the buffer, and `Received`, `Truncated`, `FromHost`
and `FromPort`. A replay on the engineering computer writes them back in the same cycles, so the
program gets the same bytes in the same scans, and the block connects to nothing and sends
nothing. The trace keeps the outputs of the `Comm.Link` blocks the same way, so a replayed program
sees each link as it was on the machine.

The example project `examples/communication/tcp_client` runs such a station step by step, on one
computer with `trust-runtime` alone: a second program plays the scale with a `TcpServer`. Its README
shows the reading collected from a stream, the scale switched off and on, the causes, the alarm and
the events, as a real run gave them.

## TCP Server

`TcpServer` serves a device or a computer that connects to the program, such as a barcode scanner,
a camera or a line computer, and exchanges bytes with it as `TcpClient` does. The runtime listens,
sends and receives on its network thread, so a scan never waits for the network.

The runtime listens only on the ports `runtime.toml` allows. `listen` in `[runtime.sockets]` lists
a port for every interface, or an address and a port for one interface:

```toml
[runtime.sockets]
listen = [2000, "192.168.10.5:2222"]
```

A block whose `LocalHost` and `Port` the list does not allow fails with `NotAllowed`, and its
`LastError` names the entry to add.

| Member | Kind | Meaning |
| --- | --- | --- |
| `Enable` | input | serves a client while TRUE; FALSE closes the client's connection |
| `LocalHost` | input | the IPv4 address of the computer to listen on; empty for every interface |
| `Port` | input | the local port to listen on |
| `RetryTime` | input | how long the block waits after the port could not listen, `T#5s` by default |
| `KeepAlive`, `TxLength`, `Send` | input | as for `TcpClient` |
| `RxBuffer`, `TxBuffer` | in-out | as for `TcpClient` |
| `Connected` | output | a client is connected |
| `ClientHost`, `ClientPort` | output | the client's address and port; empty and 0 without one |
| `Received`, `Busy`, `Done`, `Error`, `ErrorID`, `LastError` | output | as for `TcpClient` |
| `State` | output | `Connecting` while it listens without a client, `Connected` with one, `Failed` while the port cannot listen, and `Disabled` |

How the block works:

- A block serves one client at a time. Several blocks may give the same `LocalHost` and `Port`:
  the runtime listens once and gives each new client to the first block, in the program's order,
  that has none, so three blocks serve three clients at once. A client that finds every block
  busy is closed at once, and the first block's link records it as `turned_away`.
- A client that closes its connection, or whose connection is lost, frees the block for the
  next. `Error` then says how the connection ended, `ClosedByPeer`, `ConnectionLost` or
  `PeerSilent`, with the client's address and port, until the next client connects or a send is
  done. `Enable` FALSE closes the client's connection without an error, and a changed
  `LocalHost` or `Port` closes it and listens on the new address.
- A port listens while an enabled block gives it. It stops listening when the last such block is
  switched off or moves to another address, and when the program stops or restarts.
- A port the runtime cannot listen on fails every block on it that has no client: `PortInUse`
  when another program holds the port, `PortDenied` when the operating system refuses it (on
  Linux a port below 1024 needs that right), and `NotAllowed`. Any other refusal is `Other`, with
  the operating system's words in `LastError`, such as `listen on 192.168.10.6, port 2000: Cannot
  assign requested address (os error 99)` for a `LocalHost` that is no address of the computer,
  as after its address changed. The runtime tries again after the shortest `RetryTime` of the
  blocks on the port.
- A `listen` changed over the control protocol applies at once: a port it no longer allows stops
  listening, and the clients already connected stay connected.
- Receiving, sending, `KeepAlive` and the buffers work as for `TcpClient`.

The causes a server gives besides a client's:

| Cause | Value | What to check |
| --- | --- | --- |
| `PortInUse` | 9 | another program, or another socket of this one, holds the local port |
| `PortDenied` | 10 | the operating system's rights: on Linux a port below 1024 needs the right to bind it |

An engineer who knows the brands' blocks finds their job in `TcpServer`: Siemens `TCON` (passive)
with `TSEND` and `TRCV`, CODESYS `TCP_Server` with `TCP_Connection`, `TCP_Write` and `TCP_Read`,
and TwinCAT `FB_SocketListen` and `FB_SocketAccept` with `FB_SocketSend` and `FB_SocketReceive`.
One block listens, accepts, sends and receives.

A conveyor's barcode scanner connects to the controller and sends each code it reads, ending with
a carriage return and a line feed. The program keeps the last code and counts the reads.
`runtime.toml` allows the port with `listen = [2000]`:

```iecst
USING Comm;

PROGRAM Scanning
VAR
    Scanner : TcpServer;
    ScannerLink : Link;
    Code : ARRAY[0..63] OF BYTE;
    CodeLength : UDINT;
    Reads : UDINT;
    NoReply : ARRAY[0..0] OF BYTE;
    Fault : STRING[120];
END_VAR
    Scanner(Enable := TRUE, Port := 2000, RxBuffer := Code, TxBuffer := NoReply);
    IF Scanner.Received > 0 THEN
        CodeLength := Scanner.Received;
        Reads := Reads + 1;
    END_IF;
    IF Scanner.Error THEN
        Fault := Scanner.LastError;
    END_IF;
    ScannerLink(Name := 'tcp_server:P2.Scanner', AlarmDelay := T#60s);
END_PROGRAM
```

Each server is a link named `tcp_server:` and its instance path: `tcp_server:P2.Scanner` when the
configuration runs `Scanning` as `P2`. Its history holds, besides a client's events:

- `listening`: the port listens for the block, after `Enable` went TRUE or the address changed,
  and again after the port failed, with `attempts` and `down_ms` after failures;
- `turned_away`: a client found every block on the port busy, with both ends;
- `connected` and `closed`: a client's connection, the client being the peer;
- `failed`: the port could not listen, where it listens being the peer, such as `every interface,
  port 2000`.

`Detail` says `listening on every interface, port 2000` while the block waits for a client, gives
the client's address and port with how long it has been connected and the bytes each way while it
serves one, and `every interface, port 2000, attempt 3, next in 4 s` while the port cannot listen.
A `Link` that names the server raises its alarm when no client is connected for `AlarmDelay`, so
a scanner that stays connected is watched like any link. A server whose client comes only now and
then is left out of `Comm.Link`, or given a longer delay.

## UDP Socket

`UdpSocket` sends and receives UDP datagrams: whole messages, each sent and received on its own,
with no connection between the two ends. The program uses it to ask a device that answers a request
datagram, to send to a broadcast address, or to exchange cyclic datagrams with a peer. The runtime
opens the socket, sends and receives on its network thread, so a scan never waits for the network.

The runtime opens a socket only on a port that `runtime.toml` allows, and sends only to a host and
a port that it allows. `[runtime.sockets]` lists both:

```toml
[runtime.sockets]
connect = ["10.0.1.7:4002", "10.0.1.255:2222"]
listen = [4001, "192.168.10.5:4003"]
```

`listen` allows the port a socket receives on: on every interface as a port, on one interface as an
address and a port. A socket with `LocalPort` 0, which receives on a port that the network
chooses, needs no entry. `connect` allows where a send goes, as for `TcpClient`, and a broadcast
address goes only to an address entry that names it (`10.0.1.255:2222`). A socket whose
`LocalHost` and `LocalPort` `listen` does not allow fails with `NotAllowed`, a send whose
`RemoteHost` and `RemotePort` `connect` does not allow ends with `NotAllowed`, and each
`LastError` names the entry to add.

| Member | Kind | Meaning |
| --- | --- | --- |
| `Enable` | input | holds the socket open while TRUE; FALSE closes it |
| `LocalHost` | input | the IPv4 address of this computer to receive on; empty for every interface |
| `LocalPort` | input | the local port to receive on; 0 for a port that the network chooses |
| `RetryTime` | input | how long the block waits after the socket could not open, `T#5s` by default |
| `RemoteHost` | input | where a send goes: an IPv4 address, a broadcast address or a name |
| `RemotePort` | input | the port a send goes to |
| `TxLength`, `Send` | input | as for `TcpClient`: a rising edge of `Send` sends the first `TxLength` bytes of `TxBuffer` |
| `RxBuffer`, `TxBuffer` | in-out | as for `TcpClient` |
| `Ready` | output | the socket is open |
| `Received` | output | how many bytes of the datagram the latest write put into `RxBuffer`, from its first element; 0 when none arrived |
| `Truncated` | output | that datagram was longer than `RxBuffer`, and its end is lost |
| `FromHost`, `FromPort` | output | where that datagram came from; empty and 0 when none arrived |
| `Busy`, `Done`, `Error`, `ErrorID`, `LastError` | output | as for `TcpClient` |
| `State` | output | `Connecting` until the socket is open, `Connected` while it is, `Failed` while it cannot open, and `Disabled` |

How the block works:

- The runtime acts on the inputs as the block's last call left them, and writes the outputs and
  `RxBuffer` only once the program has called the block since the last write, as for `TcpClient`.
- A write puts the oldest datagram that has not been written, whole, into `RxBuffer`, from its
  first element: one datagram per write, never two together and never a part of one across two
  writes. `Received` is its length, and `FromHost` and `FromPort` say where it came from. A
  datagram longer than `RxBuffer` is cut to it and `Truncated` is TRUE. A write that finds no
  datagram sets `Received` to 0, `Truncated` to FALSE, `FromHost` to empty and `FromPort` to 0,
  so a program sees each datagram by its `FromPort`, an empty one too. A datagram needs no
  line's end or length to find where it stops, as the bytes of a TCP connection do.
- The datagrams wait for the block in the order they arrived: the runtime keeps up to 64 KiB or
  4,096 of them that the block has not taken, and the operating system's buffer holds what comes
  meanwhile. UDP loses a datagram that nothing can hold.
- A socket with `LocalPort` 0 takes only datagrams from a host and a port that `connect` allows,
  and drops the others. The link counts each one it drops, and its events record it as
  `turned_away`. A socket on a port that `listen` allows takes datagrams from any host.
- A rising edge of `Send` sends the first `TxLength` bytes of `TxBuffer` as one datagram to
  `RemoteHost` and `RemotePort` as the runtime reads them when it takes the request, so a program
  may set them in the same scan as it sets `Send`. A `TxLength` of 0 sends a datagram without
  bytes, as UDP allows. More than 65,507 bytes, the most that one IPv4 datagram carries, fail with
  `DatagramTooLarge`. `Busy` and `Done` follow `TcpClient`'s.
- A send that is refused or that the network refuses ends with `Error`, `ErrorID` and `LastError`
  at the next write, and leaves the socket open: its link stays `Connected`, records no event and
  counts no failure.
- UDP gives the sender no answer of its own. A datagram that is lost on its way, or sent to a host
  that is off, shows only in the program's protocol, as a reply that does not come. The link says
  that the socket is open, not that the other end answers: a program that needs the reply watches
  for it, as the example below does.
- A socket that cannot open fails with `PortInUse` when another socket holds the port, another
  `UdpSocket` of the program included, with `PortDenied` when the operating system refuses it (on
  Linux a port below 1024 needs that right), with `NotAllowed`, and with `Other` for any other
  reason, which `LastError` gives with where the socket opens: `open a socket on every interface,
  port 4001: <the operating system's reason>`. The runtime tries again after `RetryTime`.
- A changed `LocalHost` or `LocalPort` closes the socket and opens it on the new address, a send in
  progress ending with `Aborted`. A changed `RemoteHost` or `RemotePort` changes only where the
  next send goes. `Enable` FALSE closes the socket.
- A `listen` changed over the control protocol applies at once: a socket on a port it no longer
  allows closes with `NotAllowed` and opens again when the port is allowed. A changed `connect`
  applies to the next send and the next datagram.
- An online change keeps the socket of a block at the same path with the same `LocalHost` and
  `LocalPort`, and its datagrams wait until the program calls the block again. Stopping the
  program closes every socket, and starting it opens them anew.

The causes that a `UdpSocket` gives besides `TcpClient`'s and `TcpServer`'s:

| Cause | Value | What to check |
| --- | --- | --- |
| `DatagramTooLarge` | 14 | the message's size: UDP carries at most 65,507 bytes in one datagram |

`NotAllowed`, `CannotResolve`, `Unreachable`, `PortInUse`, `PortDenied`, `SendBusy`,
`NotConnected` (the socket is not `Ready`), `TxLengthTooLarge`, `Aborted`, `NoBuffer` and `Other`
mean what the tables of the TCP client and the TCP server give them. A UDP socket has no
connection to refuse, so it never gives `Refused`, `NoAnswer`, `ClosedByPeer`, `ConnectionLost` or
`PeerSilent`.
A send's name resolves within 5 s, `cannot resolve plc7.plant.local within T#5s`, as a `UdpSocket`
has no `Timeout`.

An engineer who knows the brands' blocks finds their job in `UdpSocket`: Siemens `TUSEND` and
`TURCV`, CODESYS `UDP_Peer` with `UDP_Send` and `UDP_Receive`, and TwinCAT `FB_SocketUdpCreate`
with `FB_SocketUdpSendTo` and `FB_SocketUdpReceiveFrom`. One block holds the socket, sends and
receives.

A tank's monitor asks its level transmitter for the level once a second. A request is a datagram
that holds the letter `L`, and the transmitter answers with a datagram that holds the level in
millimetres as decimal digits. `runtime.toml` allows the socket's port and the request's
destination with `listen = [4001]` and `connect = ["10.0.1.7:4002"]`:

```iecst
USING Comm;

PROGRAM LevelAsking
VAR
    Transmitter : UdpSocket;
    TransmitterLink : Link;
    AskTimer : TON;
    Request : ARRAY[0..0] OF BYTE := [16#4C];
    Reply : ARRAY[0..15] OF BYTE;
    Millimetres : UDINT;
    Digits : UDINT;
    i : UDINT;
END_VAR
    AskTimer(IN := Transmitter.Ready AND NOT AskTimer.Q, PT := T#1s);
    Transmitter(Enable := TRUE, LocalPort := 4001, RemoteHost := '10.0.1.7', RemotePort := 4002,
                TxLength := 1, Send := AskTimer.Q, RxBuffer := Reply, TxBuffer := Request);
    IF Transmitter.Received > 0 THEN
        Digits := 0;
        FOR i := 0 TO Transmitter.Received - 1 DO
            IF Reply[i] >= 16#30 AND Reply[i] <= 16#39 THEN
                Digits := Digits * 10 + (BYTE_TO_UDINT(Reply[i]) - 16#30);
            END_IF;
        END_FOR;
        Millimetres := Digits;
    END_IF;
    TransmitterLink(Name := 'udp:P1.Transmitter', AlarmDelay := T#30s);
END_PROGRAM
```

A program that answers a request sends to the address and port the request came from, which the
block gives in `FromHost` and `FromPort`, and that send is checked against `connect` like any
other. The entries name one port each, so a program answers only the ports they name: the asking
socket above takes `LocalPort := 4001`, which the answering side's `connect` names. A request from
any other port gets its answer refused with `NotAllowed`, and `LastError` names the entry that
would allow it. The example project below shows both.

Each socket is a link named `udp:` and its instance path: `udp:P1.Transmitter` when the
configuration runs `LevelAsking` as `P1`. Its history holds:

- `connected`: the socket opened, with `local` the address and port it receives on, and `peer` the
  same in words, such as `every interface, port 4001`; with `LocalPort` 0, the port the network
  chose;
- `closed`: the socket closed, with its cause when an error closed it, and without one when the
  block or the runtime did;
- `failed`: the socket could not open, where it opens being the peer;
- `turned_away`: a socket with `LocalPort` 0 dropped a datagram from a host and port that `connect`
  does not allow, with both ends.

A refused send, and a send that the network refuses, leave no event: they show in `ErrorID` and
`LastError` only. `Detail` says where the socket receives and, once it is open, how long it has
been open, the bytes of its datagrams each way and the datagrams it dropped: `every interface,
port 4001, open 5 s, 120 B in, 40 B out, 3 datagrams dropped`. `ctl traffic udp:P1.Transmitter`
lists each datagram with the address and port it came from or went to, and `--pcapng` takes the
datagrams as UDP packets that a protocol analyzer opens, with the events as comments. `ctl
diagnose udp:P1.Transmitter` tests the route to `RemoteHost` and gives the socket's state in
steps; it sends no datagram, since UDP has no connection to try.

The example project `examples/communication/udp_socket` runs such a monitor step by step, on one
computer, with a second `UdpSocket` that plays the level transmitter.

An ESP32-C6 runs a `UdpSocket` over its Wi-Fi network with the rules above and the limits of its
network. A datagram holds at most 1,472 bytes, the most that fits one Ethernet frame without
fragmenting, where a computer sends up to 65,507: a longer send fails with `Other` and `send to
10.0.1.7:4002: Message too long`, and the socket stays open. The chip holds at most 8 datagrams or 2
KiB that the program has not taken, and its network holds up to 8 more meanwhile; a datagram that
finds no room is lost, as UDP loses datagrams. With `LocalPort` 0 the chip chooses a port from
49,152 up, and takes only datagrams from the hosts that `connect` allows, counting the others as
dropped. The socket takes one of the chip's four sockets for blocks, and a socket keeps its
protocol from the load: when the blocks need more than four, the TCP blocks take theirs first, then
the UDP sockets, and the block that finds none of its kind reports `NoFreeSocket`. On a chip
without a network the block fails with `NoNetwork`, as every block there does.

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
cargo test -p trust-runtime --test tcp_server
cargo test -p trust-runtime --test udp_socket
cargo test -p trust-runtime --lib link_subsystem
```

`comm_links` drives a link through its states and checks an unknown name, a disabled driver and
the alarm; `comm_link_actions` switches a driver's link off and on, tests it and checks its
counters, their reset and its response time against a simulated device; `comm_faceplates` checks the pair and the faceplate against the library; `comm_guide`
compiles and runs every example of this guide; `tcp_client` runs the TCP client against servers
the test starts (the exchange, the sends and their refusals, each cause, the retry, `ctl
diagnose`, and this guide's weighing example); `tcp_server` runs the TCP server against clients the test connects
(blocks sharing a port, a client turned away, each end of a client's connection, a port in use or
not allowed, a changed address, an online change, and this guide's scanning example); `udp_socket`
runs the UDP socket against sockets the test opens (the exchange, truncation, the refusals of a
send, `LocalPort` 0 and the datagrams it drops, each cause, a changed port, an online change, the
traffic, `ctl diagnose`, and this guide's level example); the unit tests map every state of ADS
and OPC UA client connections.
