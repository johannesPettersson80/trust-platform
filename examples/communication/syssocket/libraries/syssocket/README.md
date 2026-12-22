# truST SysSocket Library

The SysSocket library lets CODESYS socket code with non-blocking sockets build and run unchanged
under the CODESYS profile (`[project] vendor_profile = "codesys"`). It declares the calls of
CODESYS's `SysSocket` library, `SysSockCreate`, `SysSockConnect`, `SysSockSend` and the others, with
CODESYS's types, constants and result codes, and it makes each socket that a program creates one of
the Comm library's blocks: `Comm.TcpClient` for a stream socket that connects, `Comm.TcpServer` for
one that listens, and `Comm.UdpSocket` for a datagram socket. A program writes each name with its
library's namespace or without it, `SysSocket.SysSockSend` or `SysSockSend`, as in a CODESYS
project. Every rule of the blocks holds for such a socket: `[runtime.sockets]` lists what it may
reach, a refusal and a failure have the block's causes and texts, and its link, such as
`tcp:SysSocket.Tcp[1]`, keeps the events and the traffic and is diagnosed as any link is. The
contract is
[specification 49, section 14](../../docs/specs/49-tcp-and-udp.md); the manual is the chapter
*SysSocket (CODESYS)* of the [Comm library guide](../../docs/guides/COMM_LIBRARY_GUIDE.md).

Sockets are non-blocking only. A program makes a socket non-blocking with `SysSockIoctl` and
`SOCKET_FIONBIO`, makes each call once a scan, and acts on `ERR_SOCK_WOULDBLOCK`. A call that would
wait on a blocking socket does nothing on the network and answers `ERR_NOT_SUPPORTED`, and the
socket's `SysSocket.Info[n].LastError` says why. A program may send several times in a scan and in
every scan, up to 4,096 bytes a scan, and one datagram a scan on a datagram socket; what it sent
before `SysSockClose` still goes to the network.

The runtime does the network's work between the scans and writes two outputs, `SockResult` and
`SockWrites`, into the blocks of the layer, and into a TCP block also `SockConnection`, the number of
its connection, by which `SysSockAccept` answers the clients in the order in which they connected. The
mapping from a block's state and error to a CODESYS result code is Rust
(`trust_runtime_core::sockets::codesys`), the same on every runtime. The files under `src/` are
Structured Text that runs inside the scan and only reads those outputs, moves bytes and calls the
blocks:

- `types.st`: CODESYS's types and constants in the namespaces `SysTypes` and `SysSocket`, and the
  result codes in `CmpErrors.Errors`.
- `slots.st`: the table of 16 sockets, and the constants `SlotCount`, `BatchSize`, `HoldSize`,
  `QueueDepth` and `NameCount` that size the library's lists.
- `engine.st`, `addresses.st`, `readiness.st`: the shared work of the calls.
- `stream_calls.st`, `datagram_calls.st`, `misc_calls.st`: the calls.
- `lookup.st`: `SysSockGetHostByName` and the addresses that stand for names.
- `short_names.st`: each type, constant and call once more, by its name without a namespace.

Add the package, and the Comm and Alarm libraries it uses, to a project's `trust-lsp.toml`:

```toml
[project]
vendor_profile = "codesys"

[dependencies]
Alarm = { path = "../../libraries/alarm", version = "0.1.0" }
Comm = { path = "../../libraries/comm", version = "0.1.0" }
SysSocket = { path = "../../libraries/syssocket", version = "0.1.0" }
```

The calls the layer does not take (`SysSockRecvMsg`, the second UDP interface,
`SysSockGetHostName`, `SysSockPing` and the calls that read or change the computer's network
settings) are not declared, so that a program that uses one does not build. Specification 49,
section 14 item 10, gives the reasons.

`SysSockInetAddr` writes the address where its second argument points, so
`SysSockInetAddr('10.0.1.7', ADR(Device.sin_addr.ulAddr))` completes a `SOCKADDRESS`.
`SysSockGetHostByName` answers at once with an address that stands for the name, and the runtime
resolves the name when the program connects or sends to that address, so `[runtime.sockets]` lists
the name or the address that it resolves to.
