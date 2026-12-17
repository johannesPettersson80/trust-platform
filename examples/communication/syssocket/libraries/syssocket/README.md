# truST SysSocket Library

The SysSocket library lets CODESYS socket code build and run unchanged under the CODESYS profile
(`[project] vendor_profile = "codesys"`). It declares the calls of CODESYS's `SysSocket` library,
`SysSockCreate`, `SysSockConnect`, `SysSockSend` and the others, with CODESYS's types, constants
and result codes, and it makes each socket that a program creates one of the Comm library's blocks:
`Comm.TcpClient` for a stream socket that connects, `Comm.TcpServer` for one that listens, and
`Comm.UdpSocket` for a datagram socket. So every rule of the blocks holds for such a socket:
`[runtime.sockets]` lists what it may reach, a refusal and a failure have the block's causes and
texts, and its link, such as `tcp:SysSocket.Tcp[1]`, keeps the events and the traffic and is
diagnosed as any link is. The contract is
[specification 49, section 14](../../docs/specs/49-tcp-and-udp.md); the manual is the chapter
*SysSocket (CODESYS)* of the [Comm library guide](../../docs/guides/COMM_LIBRARY_GUIDE.md).

Sockets are non-blocking only. A program makes a socket non-blocking with `SysSockIoctl` and
`SOCKET_FIONBIO`, makes each call once a scan, and acts on `ERR_SOCK_WOULDBLOCK`. A call that would
wait on a blocking socket does nothing on the network and answers `ERR_NOT_SUPPORTED`, and the
socket's `SysSocket.Info[n].LastError` says why.

The runtime does the network's work between the scans and writes two outputs, `SockResult` and
`SockWrites`, into the blocks of the layer; the mapping from a block's state and error to a CODESYS
result code is Rust (`trust_runtime_core::sockets::codesys`), the same on every runtime. The files
under `src/` are Structured Text that runs inside the scan and only reads those outputs, moves bytes
and calls the blocks:

- `types.st`: CODESYS's types and constants, and the result codes as the namespace `Errors`.
- `slots.st`: the table of 16 sockets, and the constants `SlotCount`, `BatchSize` and `HoldSize`
  that size it.
- `engine.st`, `addresses.st`, `readiness.st`: the shared work of the calls.
- `stream_calls.st`, `datagram_calls.st`, `misc_calls.st`: the calls.

Add the package, and the Comm and Alarm libraries it uses, to a project's `trust-lsp.toml`:

```toml
[project]
vendor_profile = "codesys"

[dependencies]
Alarm = { path = "../../libraries/alarm", version = "0.1.0" }
Comm = { path = "../../libraries/comm", version = "0.1.0" }
SysSocket = { path = "../../libraries/syssocket", version = "0.1.0" }
```

The calls the layer does not take (`SysSockRecvMsg`, the second UDP interface, name resolution,
`SysSockPing` and the calls that change the computer's network settings) are not declared, so that a
program that uses one does not build. Specification 49, section 14 item 10, gives the reasons.

`SysSockInetAddr` writes the address where its second argument points. Give it the address of a
`UDINT` variable and store the number in `sin_addr.ulAddr`: the build does not take the address of
a member of a `STRUCT OVERLAP`, so `ADR(addr.sin_addr.ulAddr)` stops it (specification 44, NX-09).
