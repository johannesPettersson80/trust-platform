# truST Comm Library

The Comm library gives the program and the HMI the state of every communication link the runtime
runs. The program declares a `Comm.Link` block naming its link, for example `modbus_tcp:0`; the
runtime fills its outputs at the start of every scan. The contract is
[specification 42](../../docs/specs/42-communication-links.md); the manual is the
[Comm library guide](../../docs/guides/COMM_LIBRARY_GUIDE.md).

The program opens TCP connections of its own with `Comm.TcpClient`. The block connects to a
host and a port that the runtime's `[runtime.sockets]` list in `runtime.toml` allows. It sends the
bytes of one `ARRAY[*] OF BYTE` and receives into another, and it says why a connection failed in
`ErrorID`, a `Comm.SocketError`, and in `LastError`. The runtime runs the connections on a
network thread of its own, so a scan never waits for the network. A dead connection shows within
45 seconds: the runtime probes a connection that has carried nothing for `KeepAlive`, and a peer
that answers nothing loses it with `PeerSilent`. The contract is
[specification 49](../../docs/specs/49-tcp-and-udp.md).

The program serves TCP clients with `Comm.TcpServer`. The block listens on a local port that
`[runtime.sockets] listen` allows and serves one client at a time; several blocks on one port serve
as many clients, each new client going to the first block without one. It gives the client's
address in `ClientHost` and `ClientPort`, and sends and receives as `Comm.TcpClient` does. A device
that opens a connection for each telegram loses none: while the program has yet to take the last
bytes of one connection, the next one waits.

The program exchanges UDP datagrams with `Comm.UdpSocket`. The block opens a socket on a local
address and port, which `[runtime.sockets] listen` allows unless the port is 0, and sends each
`TxBuffer` as one datagram to a host and port that `connect` allows. Each datagram that arrives
is written into `RxBuffer` whole, with the address and port it came from in `FromHost` and
`FromPort`. A socket with `LocalPort` 0 takes only datagrams from hosts and ports that `connect`
allows, and counts the others as dropped.

The program reads and writes the tags of a Logix controller with `Comm.EnipMessage`, an explicit
EtherNet/IP message as the `MSG` instruction sends one. The block's `Host` and `Port` must be in
`[runtime.sockets] connect`, it keeps its session between messages, and it says why a message failed
in `ErrorID`, a `Comm.EnipError`, and in `LastError`, with the controller's own CIP status in
`Status` and `ExtStatus`. A global named `<var>_quality` of type `Comm.PointQuality` takes the
quality of a point that `enip.toml` exchanges cyclically. The contract is
[specification 50](../../docs/specs/50-ethernet-ip.md).

The runtime's S7 driver reads and writes the points of an `s7.toml` in the program's globals. The
file `src/s7.st` holds the two types it writes there: `Comm.S7Quality`, the quality of a point, for
a global named like the point with `_quality` added, and `Comm.S7Error`, the cause of a failure. Its
blocks `Comm.S7Get` and `Comm.S7Put` read and write an address range of a CPU on demand, as
Siemens's `GET` and `PUT` do, over a connection of the same `s7.toml`. The contract is
[specification 51](../../docs/specs/51-s7.md).

The public namespace contains `Comm.Link`, with its alarm `LinkFailed`, the enum `Comm.LinkState`,
the blocks `Comm.TcpClient`, `Comm.TcpServer`, `Comm.UdpSocket`, `Comm.EnipMessage`, `Comm.S7Get`
and `Comm.S7Put`, the enum `Comm.SocketError`, and the enums `Comm.EnipService`,
`Comm.EnipError`, `Comm.PointQuality`, `Comm.S7Quality` and `Comm.S7Error`. The library ships the
link faceplate and its pair under `hmi/`.

Add the package, and the Alarm library it uses, to a project's `trust-lsp.toml`:

```toml
[dependencies]
Alarm = { path = "../../libraries/alarm", version = "0.1.0" }
Comm = { path = "../../libraries/comm", version = "0.1.0" }
```
