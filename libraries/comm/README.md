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
address in `ClientHost` and `ClientPort`, and sends and receives as `Comm.TcpClient` does.

The program exchanges UDP datagrams with `Comm.UdpSocket`. The block opens a socket on a local
address and port, which `[runtime.sockets] listen` allows unless the port is 0, and sends each
`TxBuffer` as one datagram to a host and port that `connect` allows. Each datagram that arrives
is written into `RxBuffer` whole, with the address and port it came from in `FromHost` and
`FromPort`. A socket with `LocalPort` 0 takes only datagrams from hosts and ports that `connect`
allows, and counts the others as dropped.

The public namespace contains `Comm.Link`, with its alarm `LinkFailed`, the enum `Comm.LinkState`,
the blocks `Comm.TcpClient`, `Comm.TcpServer` and `Comm.UdpSocket`, and the enum
`Comm.SocketError`. The library ships the link faceplate and its pair under `hmi/`.

Add the package, and the Alarm library it uses, to a project's `trust-lsp.toml`:

```toml
[dependencies]
Alarm = { path = "../../libraries/alarm", version = "0.1.0" }
Comm = { path = "../../libraries/comm", version = "0.1.0" }
```
