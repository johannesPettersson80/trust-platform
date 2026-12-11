# 49 — TCP and UDP for Structured Text

Status: decided with the owner on 11 December 2026. A program reaches other systems over TCP and
UDP through three blocks of the Comm library. The runtime does the network work, in Rust, between
the scans. Each block works on buffers the program declares, of any size; the owner asked for the
size to be a setting, and the program's own buffer is how PLCs make it one. `runtime.toml` lists
what a program may reach, and nothing else is reached. The bytes a program receives are part of
its cycle trace. Every runtime runs the blocks, chips included. They are built in this order, each
part specified here before it is built: the TCP client (§4), the TCP server (§5), UDP (§6).

## 1. Purpose

A program that must talk to a system truST has no driver for writes that system's protocol in
Structured Text over TCP or UDP. Such systems include a PLC reached by EtherNet/IP explicit
messages or S7 communication, a scanner's or a camera's text protocol, and a robot's socket
interface. Programs do the same on CODESYS (SysSocket, Net Base Services), on TwinCAT
(Tc2_TcpIp) and on Siemens controllers (TSEND, TRCV, TUSEND, TURCV). The program builds and
parses the bytes. The runtime opens the connections and moves the bytes between the scans, so a
scan never waits on the network. A replay gives the program what it received without a network.

## 2. The blocks

The Comm library (`libraries/comm`, specification 42) holds them:

| Block | What it does |
|---|---|
| `Comm.TcpClient` | keeps one TCP connection to a host and port |
| `Comm.TcpServer` | listens on a local port and serves one client at a time |
| `Comm.UdpSocket` | sends and receives UDP datagrams on a local port |

1. **The runtime does the work.** A block's Structured Text body only notes that the program called
   it and catches the rising edges of `Send`. Resolving names, connecting, accepting, sending and
   receiving are the runtime's. A compiled program calls nothing in the runtime (specification 34
   LOAD-06). The runtime therefore reaches the blocks between the scans, as it reaches
   `Comm.Link` (specification 42 §4). It finds them by a walk of the program's instances, and it
   reads and writes their members through the image's symbol and type tables, with the checks of
   that access point (specification 44 §13.3). They are not built-in blocks like `TON`, which the
   program library computes inside the scan (specification 44 §6.8).
2. **Names:** the blocks are in the `Comm` namespace, so they never collide with a program's own
   names or with another platform's, such as CODESYS's `SysSocket`. A project reaches them with
   the Comm library as a dependency, as it reaches `Comm.Link`.
3. **Cost:** as for `Comm.Link`, a program without the Comm library is not searched
   (specification 42 §4 item 5).
4. **The program's buffers:** each block exchanges bytes through two arrays the program declares
   and passes to it: `RxBuffer` and `TxBuffer`, `VAR_IN_OUT` of type `ARRAY[*] OF BYTE`.
   Variable-length arrays are allowed as in-out variables of function blocks (IEC 61131-3
   §6.5.3, Table 15). Their size is the program's choice. A block keeps the reference of the
   arrays of its last call (specification 44: a `VAR_IN_OUT` of a function block stores the
   reference of its last call's argument). Between the scans, the runtime reaches the arrays
   through that reference and its checks: the area exists, the array lies inside it, and the
   reference belongs to the running program (specification 44 §7.3).

## 3. What a program may reach

`runtime.toml` lists what the program's blocks may reach. Anything else is refused:

```toml
[runtime.sockets]
connect = ["10.0.0.5:44818", "10.0.1.0/24:102", "plc7.plant.local:48898"]
listen = [2000, 2222]
```

1. **`connect`** lists the hosts and ports a `TcpClient` may connect to and a `UdpSocket` may send
   to. An entry is `<host>:<port>`. The host is an IPv4 address, a network given as an address and
   a prefix length (`10.0.1.0/24`, every address in it), or a host name. The port is a number from
   1 to 65,535.
   - A host-name entry allows that name as a block gives it, letters in any case.
   - An address or a network entry allows the addresses it covers, whether a block gives the
     address itself or a name that resolves to it.
   - A broadcast address is reached only when an entry covers it.
2. **`listen`** lists the local ports a `TcpServer` may listen on and a `UdpSocket` may receive on
   (`LocalPort`). A `TcpServer` accepts any client on a port `listen` allows. A `UdpSocket` with
   `LocalPort` 0 sends from a port the network chooses, receives the replies to it, and needs no
   entry.
3. **An absent or empty list allows nothing.** Every block that needs it reports the refusal
   (§7).
4. **A malformed entry** is refused when `runtime.toml` is read, naming the entry, as any error of
   that file is (specification 11).
5. **A chip** never reads `runtime.toml`, so it takes both lists from its deployment record (§9).

## 4. `Comm.TcpClient`

| Member | Kind | Meaning |
|---|---|---|
| `Enable : BOOL` | input | TRUE keeps a connection to `Host` and `Port`; FALSE closes it |
| `Host : STRING[80]` | input | an IPv4 address or a host name |
| `Port : UINT` | input | the port to connect to |
| `Timeout : TIME := T#5s` | input | how long a connection attempt may take before it fails |
| `RetryTime : TIME := T#5s` | input | how long the block waits after a failed or lost connection before it connects again |
| `RxBuffer : ARRAY[*] OF BYTE` | in-out | the program's receive buffer (§2 item 4) |
| `TxBuffer : ARRAY[*] OF BYTE` | in-out | the program's send buffer (§2 item 4) |
| `TxLength : UDINT` | input | how many bytes of `TxBuffer`, from its first element, a send sends |
| `Send : BOOL` | input | a rising edge sends them |
| `Connected : BOOL` | output | the connection is open |
| `Received : UDINT` | output | how many bytes the runtime last wrote into `RxBuffer`, from its first element; 0 when none had arrived |
| `Busy : BOOL` | output | a send is in progress, and `TxBuffer` must keep its bytes |
| `Done : BOOL` | output | the last send has handed all its bytes to the network (item 3) |
| `Error : BOOL` | output | the latest attempt failed: TRUE from a failed connection or send until a connection opens or a send is done |
| `LastError : STRING[120]` | output | why (§7); kept after the block recovers |
| `State : LinkState` | output | its state as a link (§8) |

1. **Connecting:** while `Enable` is TRUE, the runtime resolves `Host`, checks it against
   `connect` (§3) and connects.
   - An attempt that has not connected within `Timeout` fails. After a failed attempt or a lost
     connection, the runtime waits `RetryTime` and tries again, for as long as `Enable` stays
     TRUE.
   - A change of `Host` or `Port` closes the connection and connects to the new address.
   - `Enable` FALSE closes the connection. A send in progress then ends with `Error`.
2. **When the runtime writes:** it writes a block's outputs and its `RxBuffer` before a scan,
   after the inputs are read and before the program runs, at the moment it fills `Comm.Link`
   (specification 42 §4 item 1). It writes a block only once the program has called it since the
   runtime last wrote it. So no output and no byte is overwritten before the program has seen it,
   and a block that is not called keeps what it last showed.
3. **Receiving:** each write puts into `RxBuffer`, from its first element, the bytes that arrived
   since the last write, as many as `RxBuffer` holds, and sets `Received` to their number.
   - Bytes that do not fit wait, in order, for the next write.
   - Elements beyond `Received` keep what they held.
   - A program that reads more slowly than the peer sends slows the peer down, through TCP's flow
     control. No byte is lost or reordered.
4. **Sending:** on a rising edge of `Send`, as the block sees it when called, the block takes
   `TxLength`. After the scan, the runtime sends that many bytes of `TxBuffer`, from its first
   element.
   - `Busy` stays TRUE until the runtime has handed all of them to the network. It reads them from
     `TxBuffer` between the scans as the network takes them, so `TxBuffer` must keep them while
     `Busy`.
   - When the send ends, `Done` is TRUE from the next write until the write after it.
   - A `TxLength` of 0 sends nothing and is done at once.
   - These are refused with `Error` (§7): a rising edge while `Busy`, a rising edge while the
     connection is not open, and a `TxLength` larger than `TxBuffer`.
5. **The buffers:** a block whose `RxBuffer` the runtime cannot reach exchanges nothing in that
   direction and reports it (§7). The same holds for `TxBuffer`. A buffer is out of reach when
   the block was never given one, or when it was given one that does not keep its value between
   the scans.
6. **Online change:** a block that is in the new program at the same path, with the same `Host`
   and `Port`, keeps its connection. Its buffers are then the variables its references name after
   the change (specification 44 §12.2). The connection of a block that is gone is closed.
7. **Stop, start and the debugger:** stopping the resource closes every connection, and starting
   it connects anew. While the debugger holds the program, no scan starts, so nothing is written,
   and the connections stay open.

## 5. `Comm.TcpServer`

| Member | Kind | Meaning |
|---|---|---|
| `Enable : BOOL` | input | TRUE serves a client on `Port`; FALSE closes the client's connection and frees the block |
| `Port : UINT` | input | the local port it listens on |
| `RxBuffer`, `TxBuffer`, `TxLength`, `Send` | in-out, input | as for `Comm.TcpClient` (§4) |
| `Connected : BOOL` | output | a client is connected |
| `ClientHost : STRING[80]`, `ClientPort : UINT` | output | the connected client's address and port; empty and 0 without one |
| `Received`, `Busy`, `Done`, `Error`, `LastError`, `State` | output | as for `Comm.TcpClient` (§4) |

1. **Listening:** while `Enable` is TRUE and `listen` allows `Port` (§3), the runtime listens on
   `Port`.
   - Several blocks may give the same port. The runtime listens once and gives each new client
     to the first block, in the order of the walk, that is enabled on that port and has no
     client.
   - A client that finds no such block is closed at once.
   - The runtime stops listening on a port when no enabled block gives it.
2. **A client's connection that ends** frees the block for the next client, whether the client
   closed it, it was lost, or `Enable` went FALSE. `LastError` says how it ended.
3. **Writing, receiving, sending and the buffers** follow §4 items 2 to 5.
4. **Online change** follows §4 item 6: a block at the same path with the same `Port` keeps its
   client.
5. **Stop, start and the debugger** follow §4 item 7.

## 6. `Comm.UdpSocket`

| Member | Kind | Meaning |
|---|---|---|
| `Enable : BOOL` | input | TRUE opens the socket; FALSE closes it |
| `LocalPort : UINT` | input | the local port it receives on; 0 for one the network chooses (§3 item 2) |
| `RemoteHost : STRING[80]` | input | where a send goes: an IPv4 address, a broadcast address or a host name |
| `RemotePort : UINT` | input | the port a send goes to |
| `RxBuffer`, `TxBuffer`, `TxLength`, `Send` | in-out, input | as for `Comm.TcpClient` (§4) |
| `Ready : BOOL` | output | the socket is open |
| `Received : UDINT` | output | how many bytes of the datagram the runtime last wrote are in `RxBuffer`; 0 when none had arrived |
| `Truncated : BOOL` | output | that datagram was longer than `RxBuffer`, and its end is lost |
| `FromHost : STRING[80]`, `FromPort : UINT` | output | where that datagram came from |
| `Busy`, `Done`, `Error`, `LastError`, `State` | output | as for `Comm.TcpClient` (§4) |

1. **Receiving:** each write (§4 item 2) puts into `RxBuffer`, from its first element, the oldest
   datagram not yet written.
   - It writes one datagram per write and never splits one across scans. A datagram longer than
     `RxBuffer` is cut to it, and `Truncated` is set.
   - Datagrams wait in the order they arrived, as many as the network holds. A datagram the
     network cannot hold is lost, as UDP loses datagrams.
2. **Sending:** a rising edge of `Send` sends the first `TxLength` bytes of `TxBuffer` as one
   datagram to `RemoteHost` and `RemotePort`, which `connect` must allow (§3).
   - `Busy` and `Done` follow §4 item 4.
   - A `TxLength` above 65,507 bytes, the most an IPv4 datagram carries, is refused.
3. **Online change** follows §4 item 6: a block at the same path with the same `LocalPort` keeps
   its socket.
4. **Stop, start and the debugger** follow §4 item 7.

## 7. Errors

`LastError` gives these texts. The link's latest error (§8) gives the same ones.

| What happened | `LastError` |
|---|---|
| the host and port are not in `connect` | `not allowed: <host>:<port> is not in [runtime.sockets] connect` |
| the port is not in `listen` | `not allowed: port <port> is not in [runtime.sockets] listen` |
| the host name does not resolve | `cannot resolve <host>` |
| the host refuses the connection | `connection refused by <host>:<port>` |
| no answer within `Timeout` | `no answer from <host>:<port> within <Timeout>` |
| the peer closed the connection | `closed by <host>:<port>` |
| the connection broke | `connection lost: <the network's reason>` |
| another program or socket holds the local port | `port <port> is in use` |
| a rising edge of `Send` while `Busy` | `send refused: the previous send is busy` |
| a rising edge of `Send` without a connection | `send refused: not connected` |
| a `TxLength` larger than `TxBuffer` | `send refused: TxLength <n> exceeds TxBuffer (<m> bytes)` |
| a datagram longer than UDP carries | `send refused: <n> bytes exceed a datagram (65,507)` |
| a buffer the runtime cannot reach (§4 item 5) | `no RxBuffer` or `no TxBuffer` |
| a chip without a free socket (§9) | `no free socket: the device has <n>` |
| a chip without a network (§9) | `the device serves no network: name one in device.toml` |

## 8. Each block is a link

Each block is a link of specification 42. Its name is its kind and the instance path the debugger
gives it:
- `tcp:<path>` for a `TcpClient`, for example `tcp:Main.Logix.Client`;
- `tcp_server:<path>` for a `TcpServer`;
- `udp:<path>` for a `UdpSocket`.

Its state:

| State | When |
|---|---|
| `Disabled` | `Enable` is FALSE |
| `Connecting` | the block resolves, connects or, as a server, waits for a client |
| `Connected` | the connection is open; for a `UdpSocket`, the socket is open |
| `Failed` | after a failed attempt, a lost connection or a refusal (§3), until it connects again |

- Its latest error is `LastError` (§7).
- Its `Detail` is the peer's address and port (`10.0.0.5:44818`). For a server without a client,
  it is the port the server listens on.
- `Comm.Link`, its alarm, the link faceplate and Devices & Connections therefore show each block
  like any other link.
- `Comm.Link`'s `Enable` and `Test` do not reach these links, as they do not reach client
  connections (specification 42 §4 items 6 and 7). The block's own `Enable` switches it.

## 9. Every runtime

1. **A computer** (Linux, Windows, macOS) does the network work on a worker thread of the
   runtime.
2. **A chip** does it with its network (`trust-platform-net`), which it polls between the scans,
   as for its Modbus TCP and MQTT drivers (specification 34).
   - Each open block takes one socket with 2 KiB buffers each way. The chip gives the socket back
     when the block's connection ends or its program is unloaded.
   - A block that finds no free socket reports `no free socket: the device has <n>`.
   - On a chip without a network, every block reports
     `the device serves no network: name one in device.toml`.
   - Host names resolve through the DNS servers of `device.toml`.
   - The chip takes the lists of §3 from its deployment record. The chip step specifies that new
     section in specification 34 §5.1.1 before it is built.
3. **Only the speed differs.** The rules of §3 to §8 are the same on every runtime. A chip moves
   at most its sockets' 2 KiB each way between two scans, so a large buffer fills over more scans
   there.

## 10. Record and replay

The runtime's writes into the blocks are changes of the cycle they precede: their outputs, and the
bytes in `RxBuffer`. Each is a change of kind 1, a variable's write, from source 8, a link
(specification 48 Appendix C, C.6). The runtime's writes into `Comm.Link` blocks are recorded the
same way. A replay writes them back at their cycles, so the program receives the same bytes in
the same scans. A replay has no network: its sends go nowhere.

## 11. The guide and the tests

1. **The guide:** the Comm library's guide (`docs/guides/COMM_LIBRARY_GUIDE.md`) gets a chapter
   for each block, each with a runnable example. A test compiles and runs every example, as
   `libraries/README.md` requires; the TCP client's example talks to a server that the test
   starts.
2. **Native tests of the runtime.** Each takes its expected values from this specification and
   names the rule it holds:
   - a `TcpClient` connects to a server the test runs, sends 10 bytes, and receives the 10 bytes
     the server echoes, in order, its `Received` values adding up to 10 (§4 items 1, 3 and 4);
   - a 4-byte `RxBuffer`, once all 10 bytes have arrived, receives them over three writes, 4, 4
     and 2, in order (§4 item 3);
   - a block the program does not call keeps its bytes and outputs until it is called (§4 item 2);
   - `Busy` holds while a send is in progress, `Done` follows once, and a rising edge while
     `Busy` is refused with its text (§4 item 4, §7);
   - a host or a port that `[runtime.sockets]` does not allow is refused with its text, and
     nothing connects (§3, §7);
   - when the server stops, the block reads `Connected` FALSE, `Failed` and the lost connection,
     and connects again after `RetryTime` once the server is back (§4 item 1, §8);
   - an online change keeps the connection of a block that stays and closes that of a block
     that is gone (§4 item 6);
   - a cycle trace of a program with a `TcpClient` replays without a network and gives the same
     bytes in the same cycles (§10);
   - two `TcpServer` blocks on one port serve two clients, and a third client is closed at once
     (§5 item 1);
   - a datagram longer than `RxBuffer` is cut and `Truncated`, and two datagrams arrive in two
     writes (§6 item 1).
3. **On a chip:** the device-in-the-loop case runs a `TcpClient` and a `UdpSocket` of an ESP32-C6
   against the bench computer over the reviewed topology.

## 12. Later steps

Each is specified before it is built:
- TLS on a `TcpClient` and a `TcpServer`;
- IPv6 addresses and networks;
- UDP multicast;
- limiting a server's clients by address;
- a layer under the CODESYS profile (specification 14) that maps CODESYS's `SysSocket` calls onto
  these blocks, so that CODESYS socket code compiles unchanged.
