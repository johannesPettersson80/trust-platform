# 49 — TCP and UDP for Structured Text

Status: decided with the owner on 11 December 2026.
- **The blocks:** a program reaches other systems over TCP and UDP through three blocks of the Comm
  library. They work as the big PLC brands' blocks for the same jobs work (§2).
- **The runtime:** it does the network work, in Rust, between the scans. Specification 52 moves
  this work into the Comm library's code, which the runtime runs outside the scans, in its steps 3
  and 4; the blocks' behaviour stays as this specification defines it.
- **The buffers:** the owner asked for the buffer size to be a setting. Each block works on buffers
  the program declares, of any size, which is how PLCs make it one.
- **What a program may reach:** `runtime.toml` lists it, and nothing else is reached (§3). A
  `UdpSocket` answers the sender of a datagram it took without an entry, as a TCP server answers
  its client (§6 item 3; the owner, 16 December 2026).
- **Fault tracing:** the owner asked that the communication be easier to trace than on CODESYS,
  TwinCAT or a Siemens controller, with clear error messages (§7, §8).
- **Every runtime** runs the blocks, chips included.

The details follow PLC practice, decided under the owner's delegation of 25 October 2026 ("do
whats professional, compare to twincat and codesys"), for the owner to review with this
specification:
- the members of each block and their defaults;
- the causes and their texts (§7);
- the events and the traffic each link keeps, and who reads them (§8);
- the 45 seconds in which a dead connection shows (§8 item 6);
- the entries refused when `runtime.toml` is read, because they would allow nothing or something
  other than they seem to (§3 items 1 and 3);
- a `VAR_TEMP` or a function's or a method's variable given as a buffer reports `NoBuffer`, as it
  keeps no value between the scans (§4 item 5);
- the shortest `Timeout` and `RetryTime` the runtime takes, 1 ms and 100 ms (§4 item 1);
- the Admin role for changing what a program may reach (§3 item 5).

They are built in this order, each step its own pull request with its part of the guide and its
tests (§12):
1. the TCP client (§4), with its errors, history, keep-alive and counters (§7; §8 items 1, 2, 6
   and 7) and its record and replay (§11);
2. the traffic and its pcapng file (§8 item 3);
3. the diagnosis (§8 item 4);
4. the build's warnings (§8 item 5);
5. the TCP server (§5);
6. UDP (§6);
7. the chips (§10 item 2), whose deployment-record section and chip-file entry are specified first.

## 1. Purpose

A program that must talk to a system truST has no driver for writes that system's protocol in
Structured Text over TCP or UDP. Such systems include a PLC reached by EtherNet/IP explicit
messages or S7 communication, a scanner's or a camera's text protocol, and a robot's socket
interface. Programs do the same on CODESYS, TwinCAT and Siemens controllers.
- The program builds and parses the bytes.
- The runtime opens the connections and moves the bytes between the scans, so a scan never waits
  on the network.
- When a connection fails, the engineer sees why, what was sent and received before it failed,
  and what to check (§7, §8).
- A replay gives the program what it received, without a network (§11).

## 2. The blocks

**Specification 52.** Its step 3 rewrites item 2: the build's table of instances and the kernel's checked access replace the runtime's search (RC-23).

The Comm library (`libraries/comm`, specification 42) holds them. An engineer who knows the blocks
of the big PLC brands finds the same jobs in them:

| truST | Siemens S7-1200 and S7-1500 | CODESYS (Net Base Services) | TwinCAT 3 (Tc2_TcpIp) |
|---|---|---|---|
| `Comm.TcpClient` keeps one TCP connection to a host and port | `TCON` (active), `TSEND`, `TRCV`; or `TSEND_C`, `TRCV_C` | `TCP_Client`, `TCP_Write`, `TCP_Read` | `FB_SocketConnect`, `FB_SocketSend`, `FB_SocketReceive` |
| `Comm.TcpServer` listens on a local port and serves one client at a time | `TCON` (passive), `TSEND`, `TRCV` | `TCP_Server`, `TCP_Connection`, `TCP_Write`, `TCP_Read` | `FB_SocketListen`, `FB_SocketAccept`, `FB_SocketSend`, `FB_SocketReceive` |
| `Comm.UdpSocket` sends and receives UDP datagrams on a local port | `TUSEND`, `TURCV` | `UDP_Peer`, `UDP_Send`, `UDP_Receive` | `FB_SocketUdpCreate`, `FB_SocketUdpSendTo`, `FB_SocketUdpReceiveFrom` |
| `Error`, `ErrorID` (a named cause), `LastError` (the cause in words) | `ERROR`, `STATUS` (a hexadecimal word) | `xError`, `eError` | `bError`, `nErrId` (a number) |

1. **One block per job, in the common pattern:** `Enable` holds a connection or a socket; a rising
   edge of `Send` starts a send; and `Busy`, `Done`, `Error` and `ErrorID` answer, as the PLCopen
   function blocks and the brands' blocks do. Each block does what the brands spread over several
   blocks, which pass a connection's handle from one to the next.
2. **The runtime does the work.** A block's Structured Text body only notes that the program called
   it, catches the rising edges of `Send` and sets `Busy` (§4 item 4). Resolving names, connecting,
   accepting, sending and receiving are the runtime's. A compiled program calls nothing in the
   runtime (specification 34 LOAD-06), so the runtime reaches the blocks between the scans, as it
   reaches `Comm.Link` (specification 42 §4):
   - It finds them by a walk of the program's instances.
   - It reads and writes their members through the image's symbol and type tables, with the
     checks of that access point (specification 44 §13.3), and their buffers as item 5 says.
   - They are not built-in blocks like `TON`, which the program library computes inside the scan
     (specification 44 §6.8).
3. **Names:** the blocks and their error type `Comm.SocketError` (§7) are in the `Comm` namespace.
   They never collide with a program's own names or with another platform's, such as CODESYS's
   `SysSocket`. A project reaches them with the Comm library as a dependency, as it reaches
   `Comm.Link`.
4. **Cost:** as for `Comm.Link`, a program without the Comm library is not searched
   (specification 42 §4 item 5).
5. **The program's buffers:** each block exchanges bytes through two arrays that the program
   declares and passes to it: `RxBuffer` and `TxBuffer`, `VAR_IN_OUT` of type `ARRAY[*] OF BYTE`.
   IEC 61131-3 allows variable-length arrays as in-out variables of function blocks (§6.5.3). So
   their size is the program's choice, as a Siemens program chooses the area of `TRCV`'s `DATA`.
   - A function block's in-out member keeps the reference of its last call's argument: its kind,
     area, offset and extent (specification 44 §7.3).
   - Between the scans, the runtime finds the member through the image's symbol and type tables:
     the instance's path, and the member's byte offset and in-out flag (specification 44 §5.7 and
     §5.8). It reads the reference there.
   - It reaches the array's bytes only after the checks of a dereference. The reference is not
     `NULL` and names a variable. Its area exists and is one whose variables keep their values
     between the scans: `M`, `G`, `R` or `P` (specification 44 §7.1). Offset plus extent lies
     inside the area.
   - The array is then the extent's bytes from the offset, one byte an element. A reference that
     fails a check leaves the buffer out of reach (§4 item 5).
   - IEC 61131-3 lets a communication function read and write a program's variables
     (§6.6.3.4.2, Figure 13, NOTE 2), and the runtime writes the program's own buffer variables.
     Finding them through a block's in-out reference between the block's calls is truST's own
     behaviour: IEC 61131-3 lets nothing outside a block use its in-out variables (Figure 13).

## 3. What a program may reach

`runtime.toml` lists what the program's blocks may reach. Anything else is refused:

```toml
[runtime.sockets]
connect = ["10.0.0.5:44818", "10.0.1.0/24:102", "plc7.plant.local:48898", "10.0.1.255:2222"]
listen = [2000, "192.168.10.5:2222"]
```

1. **`connect`** lists the hosts and ports a `TcpClient` may connect to and a `UdpSocket` may send
   to. A `UdpSocket`'s answer to the sender of a datagram it took needs no entry (§6 item 3), as a
   `TcpServer` answers its client on the connection that the client opened. An entry is
   `<host>:<port>`, and the port is a number from 1 to 65,535. The host is one of:
   - an IPv4 address;
   - a network, given as its first address and a prefix length from 0 to 32 (`10.0.1.0/24`;
     `0.0.0.0/0` is every address);
   - a host name such as `plc7.plant.local`: labels of letters, digits, hyphens and underscores
     joined by dots, as RFC 1123 has them with the underscore added. Its last label is not all
     digits, so that a mistyped address such as `10.0.0.256` is refused, not taken as a name. A
     final dot, as in `plc7.plant.local.`, names the same host, in an entry and in a block's
     `Host`.

   What the entries allow:
   - A host-name entry allows that name as a block gives it, letters in any case, whatever
     addresses it resolves to.
   - An address entry allows that address, and a network entry the addresses in it. Either
     applies whether a block gives the address itself or a name that resolves to it.
   - A broadcast goes only to an address that an address entry names, such as `10.0.1.255:2222`
     above. A network entry never allows `255.255.255.255`, so the entry `255.255.255.255/32`,
     which would allow nothing, is refused (item 4). A network of four addresses or more does not
     allow its own last address either: that address is the network's broadcast address.
   - `0.0.0.0` is no address a block can reach. No entry allows it, and an entry that names it,
     `0.0.0.0` or `0.0.0.0/32`, is refused (item 4), since a reader of the file could take it for
     every address.
   - A multicast address (224.0.0.0 to 239.255.255.255) is refused until multicast is specified
     (§13). An entry that names one, or a network inside 224.0.0.0/4, is refused (item 4).
2. **How a name is checked:** the runtime checks it against the name entries first.
   - It resolves a name only when no name entry allows it and an address or a network entry
     names the same port.
   - It then connects or sends only to an address that such an entry allows.
   - A name resolves to IPv4 addresses only (§13).
3. **`listen`** lists the local ports a `TcpServer` may listen on and a `UdpSocket` may receive on.
   An entry is a port, which allows it on every interface. An entry `<address>:<port>` allows the
   port only on the interface with that address, which the block names as `LocalHost` (§5, §6).
   - That address is one of the computer's own, so an entry with `0.0.0.0`, `255.255.255.255` or
     a multicast address is refused (item 4). A port alone is how the list allows every
     interface.
   - A `TcpServer` accepts any client that reaches a port `listen` allows. A `UdpSocket` on such
     a port takes datagrams from any host.
   - A `UdpSocket` with `LocalPort` 0 sends from a port the network chooses, and needs no entry.
     It takes only datagrams from a host and port that `connect` allows; it drops the others and
     counts them (§8 item 7).
4. **An absent or empty list allows nothing.** Every block that needs it reports the refusal and
   the entry to add (§7). A malformed entry is refused when `runtime.toml` is read, naming the
   list, the entry and what to write instead, as any error of that file is (specification 11).
   Spaces around an entry are dropped, as in the file's other lists.
5. **Who may change the lists:** they are what keeps a program from reaching other systems. So
   changing either over the control protocol (`config.set` with `sockets.connect` or
   `sockets.listen`) needs the Admin role, as the other security settings do (specification 11).
   - The value is the whole list, written as `runtime.toml` writes it: `sockets.connect` an array
     of texts, `sockets.listen` an array of ports and texts. Any other value refuses the request,
     `invalid config value for 'sockets.connect': expected array of strings`, or for `listen`
     `expected array of ports and strings`.
   - Each entry is checked as item 4 says, and a malformed one refuses the whole request, naming
     the key and the entry, for example `invalid config value for 'sockets.connect': entry
     '10.0.1.5/24:102': write the network with its first address, 10.0.1.0/24`.
   - A changed list applies at once, as the list of `runtime.toml` does when a program starts:
     each block's next attempt reads it, those of the blocks already connecting included, and an
     open connection stays open.
   - `config.set` does not write `runtime.toml`. Whenever the runtime reads that file again, at
     its next start or when a restart loads a stopped program again, the file's lists apply.
   - A program installed with `program.install` brings its project's lists along (specification 34
     §11.2), which the computer's `runtime.toml` then holds.
   - `config.get` gives both lists as `runtime.toml` writes them: an entry of `listen` that names
     no interface as its port, a number, and every other entry as its text, a host name in lower
     case and without a final dot.
6. **A chip** never reads `runtime.toml`, so it takes both lists from its deployment record (§10).

## 4. `Comm.TcpClient`

| Member | Kind | Meaning |
|---|---|---|
| `Enable : BOOL` | input | TRUE keeps a connection to `Host` and `Port`; FALSE closes it |
| `Host : STRING[80]` | input | an IPv4 address or a host name |
| `Port : UINT` | input | the port to connect to |
| `Timeout : TIME := T#5s` | input | how long a connection attempt may take before it fails |
| `RetryTime : TIME := T#5s` | input | how long the block waits after a failed or lost connection before it connects again |
| `KeepAlive : TIME := T#30s` | input | how long an idle connection waits before it is probed (§8 item 6); `T#0s` for none |
| `RxBuffer : ARRAY[*] OF BYTE` | in-out | the program's receive buffer (§2 item 5) |
| `TxBuffer : ARRAY[*] OF BYTE` | in-out | the program's send buffer (§2 item 5) |
| `TxLength : UDINT` | input | how many bytes of `TxBuffer`, from its first element, a send sends |
| `Send : BOOL` | input | a rising edge sends them |
| `Connected : BOOL` | output | the connection is open |
| `Received : UDINT` | output | how many bytes the runtime last wrote into `RxBuffer`, from its first element; 0 when none had arrived |
| `Busy : BOOL` | output | a send is in progress, and `TxBuffer` must keep its bytes |
| `Done : BOOL` | output | the last send has handed all its bytes to the network (item 4) |
| `Error : BOOL` | output | the latest attempt failed: TRUE from a failed connection or send until a connection opens or a send is done |
| `ErrorID : SocketError` | output | why, as a named cause a program can test (§7); `SocketError#None` without an error |
| `LastError : STRING[120]` | output | why in words, with the address (§7); kept after the block recovers |
| `State : LinkState` | output | its state as a link (§9) |

1. **Connecting:** while `Enable` is TRUE, the runtime checks `Host` and `Port` against `connect`,
   resolving a name as §3 item 2 says, and connects.
   - Each block has its own connection; two blocks may connect to the same host and port.
   - An attempt that has not connected within `Timeout` fails; the resolution of a name is part
     of the attempt. After a failed attempt or a lost connection, the runtime waits `RetryTime`
     and tries again, for as long as `Enable` stays TRUE. After the peer closes the connection
     or the connection is lost, the next attempt also waits for the block to take the last bytes
     (item 3).
   - Windows tries again itself when a host refuses a connection, and reports the refusal only
     after those tries, about 2 s later. So on Windows a block whose `Timeout` is shorter reports
     `NoAnswer` where Linux and macOS report `Refused`.
   - A block asks the name servers one query at a time: while its query is unanswered, its next
     attempt waits for that query's answer, within its own `Timeout`, instead of asking again. An
     answer that comes after its attempt failed is not used.
   - A `Timeout` below 1 ms counts as 1 ms, and a `RetryTime` below 100 ms as 100 ms. So a block
     whose attempts fail at once, such as one refused by its own computer, tries at most ten
     times a second.
   - A change of `Host` or `Port` closes the connection and connects to the new address. A send
     in progress then ends with `Aborted` (§7).
   - `Enable` FALSE closes the connection. Bytes already handed to the network still go, and a
     send in progress ends with `Aborted`. Both `Enable` FALSE and a change of `Host` or `Port`
     drop the bytes the block has yet to take.
   - The runtime acts on the inputs as the block's last call left them. Before its first call a
     block does nothing. A block the program stops calling keeps its connection, its retries and
     its keep-alive, and its received bytes wait, and with them its next connection (item 3).
2. **When the runtime writes:** it writes a block's outputs and its `RxBuffer` before a scan,
   after the inputs are read and before the program runs, at the moment it fills `Comm.Link`
   (specification 42 §4 item 1).
   - It writes a block only once the program has called it since the runtime last wrote it, since
     the resource started, or since an online change. So no output and no byte is overwritten
     before the program has seen it, and a block that is not called keeps what it last showed.
   - Every output changes only then, but `Busy`, which the block sets itself (item 4).
   - **A write shows the end of a connection before what came after it.** When the connection that
     the last write showed has ended, the write shows that end: `Connected` is FALSE, and `Error` is
     TRUE with the end's cause. Another connection that has opened since shows at the write after it,
     with its bytes, whether it is open still or has ended too, and so does an attempt that failed
     since. So a program that starts its protocol anew at each rising edge of `Connected` never takes
     one connection for another, and it always sees why a connection ended.
3. **Receiving:** each write puts into `RxBuffer`, from its first element, the bytes that arrived
   since the last write, as many as `RxBuffer` holds, and sets `Received` to their number.
   - Bytes that do not fit wait, in order, for the next write.
   - Elements beyond `Received` keep what they held.
   - A program that reads more slowly than the peer sends slows the peer down, through TCP's flow
     control. No byte is lost or reordered. On a computer, the runtime keeps at most 64 KiB that a
     block has not taken. At 64 KiB it looks for one more byte without taking it. If a byte
     waits, the runtime leaves it until there is room. Otherwise it can see the peer close.
   - When the peer closes the connection or the connection is lost, its bytes wait for the
     block. A client connects again and a server serves its next client only once the block has
     taken the last byte (§5 item 1), unless `RxBuffer` is out of reach (item 5).
   - `Enable` FALSE or a change of address drops the bytes still waiting (item 1).
     A write never gives the bytes of two connections.
   - A connection that opens while the runtime writes the blocks shows at the next write, and its
     bytes never come before it: a write gives them only with the outputs that show it, or later.
4. **Sending:** a rising edge of `Send`, as the block sees it when called, asks for a send. The
   block notes `TxLength` and sets `Busy` in that call. Between the scans, the runtime takes the
   request and checks it, in this order:
   1. a send already in progress: `SendBusy`;
   2. no open connection: `NotConnected`;
   3. a `TxBuffer` out of reach (item 5): `NoBuffer`;
   4. a `TxLength` larger than `TxBuffer`: `TxLengthTooLarge`.

   A refused request ends at the next write. `Error` is then TRUE, with its `ErrorID` and its text
   (§7), and `Busy` is FALSE unless an earlier send goes on. A request that finds no open
   connection although the block's last write showed `Connected` comes from a program that could
   not know: the connection ended after that write. It ends with the end's cause instead of
   `NotConnected`, as a send that the end interrupts does, so that `ErrorID` and `LastError` keep
   why the connection ended. It ends so too when another connection has opened since: what the
   program asks belongs to the connection that the last write showed, and no later one gets it.
   A request that passes with a
   `TxLength` of 0 sends nothing and is done at once. Otherwise the runtime sends that many bytes of
   `TxBuffer`, from its first element:
   - at once, without waiting to gather more (no Nagle delay), as a PLC protocol's requests need;
   - reading them from `TxBuffer` between the scans, no later than the network takes them. So
     `TxBuffer` must keep them while `Busy`, as the brands' send blocks require.
   - `Busy` stays TRUE until the runtime has handed all of them to the network. `Done` is then
     TRUE from the next write until the write after it.
   - The runtime hands them to the network at most 16 KiB at a time, so that `Busy` follows what
     the network has taken on every system. Handed a whole large send at once, Windows ended it at
     once although the peer had read nothing.
   - A send that the connection's end interrupts ends with `Error` and the connection's cause,
     or with `Aborted` (item 1).
5. **The buffers:** a block whose `RxBuffer` the runtime cannot reach (§2 item 5) receives
   nothing and reports `NoBuffer` (§7). The runtime drops the waiting bytes when the connection
   ends or the queue fills, even if the connection is still open, so the block cannot hold up
   the end or the next client. A send whose `TxBuffer` the runtime cannot reach ends with
   `NoBuffer` too.
   - A program that builds gives buffers the runtime can reach:
     - every call binds both buffers, as every call of a function block binds its in-out
       variables; a call without one does not build;
     - a variable of a program, of a function block instance or of a global list keeps its value
       between the scans, located at `%I`, `%Q` or `%M` or not;
     - a function's or a method's variable or a `VAR_TEMP` keeps none: its call has ended when the
       runtime moves the bytes (specification 44 §7.3), so a block that is given one reports
       `NoBuffer`, `its variable keeps no value between the scans`.
   - `NoBuffer` reports any reference that fails a check of §2 item 5, and only for a block the
     program has called since the resource started or since an online change.
6. **Online change:** a block that is in the new program at the same path, with the same `Host`
   and `Port`, keeps its connection. The connection of a block that is gone is closed.
   - An online change does not carry an in-out member (specification 44 §12.2). So the block's
     buffers are out of reach until the program calls it again.
   - Until then, its received bytes wait (item 3), and a send it asked for before the change
     waits for that call; a send in progress goes on, since the runtime read its bytes when it
     took the send. No error is reported.
7. **Stop, start and the debugger:** stopping the resource closes every connection, and starting
   it connects anew. While the debugger holds the program, no scan starts, so nothing is written,
   and the connections stay open.

## 5. `Comm.TcpServer`

| Member | Kind | Meaning |
|---|---|---|
| `Enable : BOOL` | input | TRUE serves a client on `Port`; FALSE closes the client's connection and frees the block |
| `LocalHost : STRING[80]` | input | the local address it listens on; empty for every interface (§3 item 3) |
| `Port : UINT` | input | the local port it listens on |
| `RetryTime : TIME := T#5s` | input | how long the block waits after it could not listen before it tries again |
| `KeepAlive` | input | as for `Comm.TcpClient` (§4) |
| `RxBuffer`, `TxBuffer`, `TxLength`, `Send` | in-out, input | as for `Comm.TcpClient` (§4) |
| `Connected : BOOL` | output | a client is connected |
| `ClientHost : STRING[80]`, `ClientPort : UINT` | output | the connected client's address and port; empty and 0 without one |
| `Received`, `Busy`, `Done`, `Error`, `ErrorID`, `LastError`, `State` | output | as for `Comm.TcpClient` (§4) |

1. **Listening:** while `Enable` is TRUE and `listen` allows `LocalHost` and `Port` (§3), the
   runtime listens on them.
   - `LocalHost` is empty, for every interface, or an IPv4 address of the computer. Any other
     text, a name or `0.0.0.0` among them, is no entry of `listen` and is refused with
     `NotAllowed` (§7).
   - Several blocks may give the same address and port, as several passive connections of an
     S7-1500 may. The runtime listens once. It gives each new client to the first block, in the
     order of the walk, that is enabled on that address and port and is free: it has no client,
     and has taken the last bytes of the one before (§4 item 3).
   - The writes before one scan show the clients that had connected when the first of them began,
     and none that came later. So no scan shows a client without those that came before it,
     whichever blocks have them. Only a block that has yet to show the end of its client before
     (§4 item 2) shows its new one a write later.
   - A client that finds no free block waits, connected, when the client of one of them has left
     and that block has yet to take its last bytes, and gets the first block that is free. The
     clients after it wait behind it, in the order they came.
   - When the clients of all blocks are connected still, the port closes the new client at once,
     and the link of the first block, in the order of the walk, that is enabled on that address
     and port records it as `turned_away` (§8 item 2). So one link records the clients a port
     turns away, and one throttle counts them. A client that closed its connection before the new
     one came has left, unless its end stands behind more bytes than the runtime keeps for a
     block (§4 item 3).
   - A failure to listen (`NotAllowed`, `PortInUse`, `PortDenied`, §7) is tried again
     `RetryTime` after the failure, for as long as `Enable` stays TRUE. Each block enabled on the
     address and port that has no client shows the failure: a block enabled on it later, and a
     block whose client leaves, at once. When their `RetryTime` differ, the shortest of them
     applies, so that no block waits longer than its own. It applies as the blocks on the port
     are at each moment, as a timer's preset does. A block enabled on the port after the failure
     with a shorter `RetryTime`, or a `RetryTime` made shorter, brings the next attempt forward,
     and the port tries again at once when that time has already passed since the failure. When
     the block with the shortest leaves, the next attempt comes the shortest `RetryTime` of the
     others after the failure.
   - Another error of the operating system is `Other`, and is tried again in the same way. Its
     text says where the block listens, for example `listen on 192.168.10.6, port 2000: Cannot
     assign requested address (os error 99)` for a `LocalHost` that is no address of the computer.
     A port that can no longer accept clients, for example when the runtime has no free file
     descriptor, stops listening with `accept a client on every interface, port 2000: <the
     operating system's reason>`.
   - A changed `listen` applies at once (§3 item 5): a port that it no longer allows stops
     listening and fails with `NotAllowed`. The clients already connected stay connected.
     An accepted client waiting for a block still gets the first free one.
   - The runtime stops listening on a port when no enabled block gives it.
2. **When the client closes the connection or the connection is lost**, the block is free for
   the next client once it has taken the last bytes (§4 items 3 and 5). `Enable` FALSE or a
   change of `LocalHost` or `Port` drops any bytes still waiting.
   A block of the SysSocket layer serves one client only. It is free again once it has been
   switched off and enabled again (§14 item 8).
   - `Connected` goes FALSE, `ClientHost` and `ClientPort` become empty and 0, and `State`
     `Connecting`, as the block listens again (item 3), or `Failed` while its port cannot listen
     (item 1). One write shows this also when the next client is there already (§4 item 2).
   - A connection the client closed or that was lost shows its cause, as a `TcpClient`'s does:
     `Error` is TRUE with `ClosedByPeer`, `ConnectionLost`, `PeerSilent` or `Other`, and
     `LastError` says how it ended, with the client's address and port. `Error` stays TRUE until
     the next client connects or a send is done (§4).
   - `Enable` FALSE closes the client's connection without an error, as it closes a `TcpClient`'s
     (§4 item 1). A send in progress then ends with `Aborted`.
   - A change of `LocalHost` or `Port` closes the client's connection and listens on the new
     address. A send in progress then ends with `Aborted`.
3. **Without a client**, the block's link is `Connecting`, and its `Detail` says where it listens
   (§9). A program that watches it with `Comm.Link` gets the alarm when no client comes within the
   alarm's delay, as for any link that does not finish connecting (specification 42 §4 item 4).
   A server whose client comes only now and then is left out of `Comm.Link`, or given a longer
   delay.
4. **Writing, receiving, sending and the buffers** follow §4 items 2 to 5. The runtime acts on
   the inputs as the block's last call left them, and before its first call the block does nothing
   (§4 item 1).
5. **Online change** follows §4 item 6: a block at the same path with the same `LocalHost` and
   `Port` keeps its client.
6. **Stop, start and the debugger** follow §4 item 7. Stopping the resource also stops every
   port listening, at once; a port listens again once the program calls an enabled block on it.

## 6. `Comm.UdpSocket`

| Member | Kind | Meaning |
|---|---|---|
| `Enable : BOOL` | input | TRUE opens the socket; FALSE closes it |
| `LocalHost : STRING[80]` | input | the local address it receives on; empty for every interface (§3 item 3) |
| `LocalPort : UINT` | input | the local port it receives on; 0 for one the network chooses (§3 item 3) |
| `RetryTime : TIME := T#5s` | input | how long the block waits after it could not open the socket before it tries again |
| `RemoteHost : STRING[80]` | input | where a send goes: an IPv4 address, a broadcast address or a host name |
| `RemotePort : UINT` | input | the port a send goes to |
| `RxBuffer`, `TxBuffer`, `TxLength`, `Send` | in-out, input | as for `Comm.TcpClient` (§4) |
| `Ready : BOOL` | output | the socket is open |
| `Received : UDINT` | output | how many bytes of the datagram the runtime last wrote are in `RxBuffer`; 0 when none had arrived |
| `Truncated : BOOL` | output | that datagram was longer than `RxBuffer`, and its end is lost |
| `FromHost : STRING[80]`, `FromPort : UINT` | output | where that datagram came from |
| `Busy`, `Done`, `Error`, `ErrorID`, `LastError`, `State` | output | as for `Comm.TcpClient` (§4) |

1. **Opening:** while `Enable` is TRUE, the runtime opens the socket on `LocalHost` and
   `LocalPort`, which `listen` must allow unless `LocalPort` is 0 (§3 item 3). A failure to open
   it is tried again after `RetryTime`, for as long as `Enable` stays TRUE.
   - `LocalHost` is empty, for every interface, or an IPv4 address of the computer, as a
     `TcpServer`'s is (§5 item 1). With `LocalPort` 0 no entry of `listen` is needed, but a
     `LocalHost` that is `0.0.0.0` or no IPv4 address is still refused with `NotAllowed`: `not
     allowed: LocalHost <LocalHost> is no address of this computer; leave LocalHost empty for
     every interface`.
   - Opening takes no time on the network, so the link is `Connecting` only until the write
     after the socket opened. With `LocalPort` 0, the network chooses the port each time the
     socket opens; the events and the link's `Detail` give it (§8 item 2, §9).
   - The socket does not open with `PortInUse` when another socket holds the port, another
     `UdpSocket` of the program included, with `PortDenied`, or with `Other` and where it opens:
     `open a socket on every interface, port 5005: <the operating system's reason>`.
   - A changed `listen` applies at once (§3 item 5): a socket on a port that it no longer allows
     closes with `NotAllowed` and is tried again after `RetryTime`, as a server's port stops
     listening (§5 item 1). A changed `connect` applies to the next send and the next datagram.
   - Another error of the open socket closes it with `Other` (`receive on every interface, port
     5005: <the operating system's reason>`), and it opens again after `RetryTime`. Windows
     reports an ICMP message that refused an earlier datagram as an error of the socket's next
     receive; the runtime ignores it, as Linux and macOS report none to a socket that sends to
     several hosts.
   - A change of `LocalHost` or `LocalPort` closes the socket and opens it on the new address, and
     `Enable` FALSE closes it. A send in progress then ends with `Aborted`. A change of
     `RemoteHost` or `RemotePort` only changes where the next send goes.
   - The socket may send to a broadcast address, which only an address entry of `connect` allows
     (§3 item 1).
   - The runtime acts on the inputs as the block's last call left them, and before its first call
     the block does nothing (§4 item 1).
   - To its block an open socket is what a connection is to a `TcpClient` (§4 items 2 to 4). The end
     of a socket shows before the socket that opened again, a datagram never comes before the write
     that shows its socket open, and what the program asked of a socket that has closed goes to no
     later one.
2. **Receiving:** each write (§4 item 2) puts into `RxBuffer`, from its first element, the oldest
   datagram not yet written.
   - It writes one datagram per write and never splits one across scans. A datagram longer than
     `RxBuffer` is cut to it, and `Truncated` is set.
   - `Received` is how many of its bytes are in `RxBuffer`, and `FromHost` and `FromPort` say where
     it came from. Elements beyond `Received` keep what they held. A write that finds no datagram
     sets `Received` to 0, `Truncated` to FALSE, `FromHost` empty and `FromPort` 0, so a program
     sees each datagram, an empty one too, by its `FromPort`.
   - Datagrams wait in the order they arrived, as many as the network holds. A datagram the
     network cannot hold is lost, as UDP loses datagrams. On a computer, the runtime keeps the
     datagrams a block has not taken until they hold 64 KiB or number 4,096, and then reads no more
     of the socket until the block takes one; the operating system's buffer holds what comes
     meanwhile, as far as it can.
   - The datagrams of a socket that closed wait for the block until the socket opens again. Those
     it has not taken then are dropped. When the program changes `LocalHost` or `LocalPort` or
     sets `Enable` to FALSE, it gives up the waiting datagrams at once, as a TCP block does
     with its bytes (§4 item 3).
   - With `LocalPort` 0, only datagrams from a host and port that `connect` allows are taken (§3
     item 3). An address or a network entry allows its addresses at its port. A host-name entry
     allows, at its port, the addresses that the name resolved to for the block's sends since the
     socket opened, as no address names the name. Each datagram is checked against the lists as
     they are when it arrives. A datagram from elsewhere is dropped before the program sees it:
     the link counts it and records it as `turned_away` (§8 items 2 and 7).
3. **Sending:** a rising edge of `Send` asks for a send of the first `TxLength` bytes of
   `TxBuffer`, as one datagram, to `RemoteHost` and `RemotePort` as the runtime reads them when it
   takes the request.
   - The runtime checks the request in the order of §4 item 4, where an open connection means an
     open socket. It then refuses a `TxLength` above 65,507 bytes, the most an IPv4 datagram
     carries (`DatagramTooLarge`). Last, it checks `RemoteHost` and `RemotePort` against
     `connect`, resolving a name as §3 item 2 says. A UDP socket has no `Timeout`, so a name's
     resolution ends within 5 s, the default `Timeout` of a `TcpClient`: `cannot resolve <host>
     within T#5s`. The socket asks the name servers one query at a time, as a `TcpClient` does (§4
     item 1). A send to another name than the unanswered query's waits for its end within these
     5 s, does not use its answer, and then asks for its own name.
   - **An answer** needs no entry of `connect`. A send to the address and port of a datagram
     that the socket took since it opened answers that datagram's sender, as a `TcpServer`
     answers its client on the connection that the client opened (owner, 16 December 2026: "what
     is most professional and best for the end user"). A UDP server so answers clients whose
     ports the network chose, which no entry could name.
     - The socket keeps the newest 64 senders that it took a datagram from, each address and
       port once, and forgets them when it closes. A sender is kept as the datagram arrives, and
       a datagram the socket drops (item 2) keeps none.
     - The send answers when `RemoteHost` is the sender's IPv4 address, as `FromHost` gives it,
       and `RemotePort` its port. A name, another port of the same host, a sender the socket no
       longer keeps, a broadcast address and `0.0.0.0` are checked against `connect` as any
       destination is.
     - A datagram's sender address can be forged. A program that answers every datagram can so
       be made to send to a host that never asked, so a program answers only the requests it
       expects, as the example's transmitter answers only a request that starts with `L` (§12
       item 1).
   - A `TxLength` of 0 sends a datagram without bytes, as UDP allows.
   - The datagram goes to the first address the lists allow. The network may refuse it with
     `Unreachable` (`no route to <host>`, `network unreachable for <host>`) or `Other` (`send to
     <host>:<port>: <the operating system's reason>`).
   - `Busy` and `Done` follow §4 item 4: `Busy` stays TRUE until the runtime has handed the
     datagram to the network, and `Done` is TRUE from the next write. A send that the checks or the
     network refuse ends with `Error`, its `ErrorID` and its text at the next write.
   - A send is no attempt to open the socket. One that fails leaves the socket open and its link
     `Connected`, records no event and counts no failure (§8 items 2 and 7), as a refused send of a
     `TcpClient` does. UDP gives no answer of its own, so a datagram that is lost on its way shows
     only in the program's protocol, as a reply that does not come.
4. **Online change** follows §4 item 6: a block at the same path with the same `LocalHost` and
   `LocalPort` keeps its socket, and its datagrams wait until the program calls it again.
5. **Stop, start and the debugger** follow §4 item 7: stopping the resource closes every socket,
   and starting it opens them anew. While the debugger holds the program, the sockets stay open
   and their datagrams wait, as item 2 bounds them.

## 7. Errors

`Comm.SocketError` names each cause, so that a program can react to it, for example by trying
again after `NoAnswer` and raising an alarm after `NotAllowed`. `LastError` says what happened and
where; the link's latest error (§9) is the same text. The runtime gives a link's latest error with
its cause's name and what to check, as this table gives them. So Devices & Connections shows all
three without a rule of its own. The events and the diagnosis name the same causes (§8).

- A latest error keeps its cause after the block recovers, as `LastError` keeps its text (§4),
  while `ErrorID` reads `None` again.
- What to check is the text of the table's last column without its code marks and its references
  to sections, for example `the cable, a switch or the peer went down` for `PeerSilent`.

| `ErrorID` | Value | `LastError` | What to check |
|---|---|---|---|
| `None` | 0 | empty | |
| `NotAllowed` | 1 | `not allowed: <host>:<port> is not in [runtime.sockets] connect`, or `not allowed: port <port> is not in [runtime.sockets] listen` for a server on every interface, or `not allowed: <LocalHost>:<port> is not in [runtime.sockets] listen` for a server on one address, or `not allowed: LocalHost 0.0.0.0 is no address of this computer; leave LocalHost empty for every interface`, the same for a UDP socket with `LocalPort` 0 whose `LocalHost` is no IPv4 address (§6 item 1), or `not allowed: <address> is a broadcast address; name it in [runtime.sockets] connect`, or `not allowed: <address> is no address to reach` for `0.0.0.0` and a multicast address, which no entry allows (§3 item 1) | the entry to add to `runtime.toml`, which the text names; for an address no entry allows, the block's `Host` |
| `CannotResolve` | 2 | `cannot resolve <host>`, or `cannot resolve <host> within <Timeout>` when the name servers have not answered within the attempt's `Timeout`, for a UDP socket's send within `T#5s` (§6 item 3) | the name's spelling; the DNS servers that the computer or the chip uses |
| `Refused` | 3 | `connection refused by <host>:<port>` | nothing listens on that port of the host: whether the device's server for that protocol is switched on, and whether the port is right |
| `NoAnswer` | 4 | `no answer from <host>:<port> within <Timeout>` | whether the host is on and the address right; a firewall that drops the connection |
| `Unreachable` | 5 | `no route to <host>`, or `network unreachable for <host>` | the network of the computer or the chip: the cable or the Wi-Fi, the address and network mask, the gateway |
| `ClosedByPeer` | 6 | `closed by <host>:<port>` | the peer's own log: its limit of connections, a request it refused, an idle timeout |
| `ConnectionLost` | 7 | `connection lost to <host>:<port>: <reason>` | the peer, or a device between, reset the connection (a firewall's idle timeout, a restarted peer) |
| `PeerSilent` | 8 | `<host>:<port> answered nothing for <n> s`, `<n>` the connection's limit of §8 item 6 | the cable, a switch or the peer went down (§8 item 6) |
| `PortInUse` | 9 | `port <port> is in use` | another program, or another socket of this one, holds that local port |
| `PortDenied` | 10 | `port <port> is refused by the operating system` | the operating system's rights: on Linux a port below 1024 needs the right to bind it |
| `SendBusy` | 11 | `send refused: the previous send is busy` | the program waits for `Done` before the next rising edge of `Send` |
| `NotConnected` | 12 | `send refused: not connected` | the program sends only while `Connected` (`Ready` for UDP) |
| `TxLengthTooLarge` | 13 | `send refused: TxLength <n> exceeds TxBuffer (<m> bytes)` | `TxLength`, or the size of `TxBuffer` |
| `DatagramTooLarge` | 14 | `send refused: <n> bytes exceed a datagram (65,507)` | the message's size: UDP carries at most 65,507 bytes in one datagram |
| `Aborted` | 15 | `send aborted: Enable went FALSE`, or `send aborted: Host or Port changed`, or for a server `send aborted: LocalHost or Port changed`, or for a UDP socket `send aborted: LocalHost or LocalPort changed` | the program waits for `Done` or `Error` before it switches the block off or changes its address |
| `NoBuffer` | 16 | `no RxBuffer: <why>`, or `no TxBuffer: <why>` | pass a variable that keeps its value between the scans: one of a program, of a function block instance or of a global list |
| `NoFreeSocket` | 17 | `no free socket: the device has <n> for blocks` | fewer blocks open at once on that chip, or a chip with more (§10) |
| `NoNetwork` | 18 | `the device serves no network: name one in device.toml` | the chip's `device.toml` (§10) |
| `Other` | 19 | `<what failed>: <the operating system's reason>` | the operating system's reason, which the text gives |

1. **A well-known port names its protocol:** 102 S7 communication, 502 Modbus TCP, 2222
   EtherNet/IP I/O, 4840 OPC UA, 1883 and 8883 MQTT, 11740 CODESYS, 44818 EtherNet/IP, and 48898
   ADS. A text then gives it after the port, for example
   `connection refused by 10.0.1.7:102 (S7 communication)`.
2. **The operating system's own code:** on a computer, a text of a cause that the operating system
   reported ends with that system's code, for example `(os error 111)`.
3. **Length:** a text is cut to 120 characters, the length of `Comm.Link`'s `LastError`. A text
   that ends with the operating system's code keeps the code whole: the text before it is cut and
   ends with `...`. On Windows, for example, a reset connection reads `connection lost to
   10.0.1.7:102 (S7 communication): An existing connection was forcibly closed by th... (os error
   10054)`.

## 8. Fault tracing

On the brands' blocks, a failed connection gives a status number, and the engineering tool shows
the connection's state. Seeing the bytes that went each way takes a second tool, such as Wireshark
on a mirrored switch port, set up before the fault comes back. truST keeps what an engineer needs
to trace a block's communication in the runtime, always, for every block, on every runtime:

1. **A named cause and words:** `ErrorID` and `LastError` (§7). Devices & Connections shows each
   error with what to check beside it.
2. **The history:** the runtime records events of type `socket` in its event store, which
   `events.tail` and `ctl events` read (specification 11).
   - `connected`: a connection opens, with the local and the remote address and port. After
     failures, it also gives `attempts`, the failed attempts since the connection was last open,
     since `Enable` went TRUE or since `Host` or `Port` changed, and `down_ms`, how long the link
     was down since then.
   - `closed`: a connection ends, with its cause, how long it was open, and the bytes each way.
     The cause is `ClosedByPeer`, `ConnectionLost`, `PeerSilent`, or `Other` for another error of
     the operating system. It is `None` when the block closed the connection because `Enable`
     went FALSE or `Host` or `Port` changed (a server's `LocalHost` or `Port`), and when the
     runtime closed it because the program stopped or restarted or an online change removed the
     block (§4 items 6 and 7).
   - `failed`: the first failed attempt after the block was enabled, after `Host` or `Port`
     changed or after its connection ended, and each change of the cause after it, with the
     failed attempts so far as `attempts`. Further attempts that fail for the same cause are
     counted in `attempts`, not recorded. A refused send is no attempt and records nothing.
   - `turned_away`: a server closed a client that found no free block (§5 item 1), with the
     local and the client's address and port.
   - `listening`: a server's port listens for the block, after `Enable` went TRUE or `LocalHost`
     or `Port` changed, and again after it failed to listen. After failures, it gives `attempts`
     and `down_ms` as `connected` does, `down_ms` counting from when the port stopped listening,
     or from `Enable` going TRUE or the change when it has not listened since. A block that
     serves a client records neither the port's failure to listen nor its listening again, as
     it shows neither (§5 item 1).
   - For a server, `connected` is a client's connection, its `peer` the client, and `failed` an
     attempt to listen. For `failed` and `listening`, `peer` is where the block listens: `every
     interface, port 2000` or `192.168.10.5, port 2000`. After `listening`, the attempts are
     counted anew, as after a connection's end.
   - For a UDP socket, `connected` is its socket opening, with `local` the address and port it
     receives on (`0.0.0.0:5005` for every interface) and `peer` the same in words (`every
     interface, port 5005`), each with the port the network chose for `LocalPort` 0. `closed` is
     the socket closing, with how long it was open and the bytes of its datagrams each way; its
     cause is `None` when the block or the runtime closed it, as for a connection, and otherwise
     the error that closed it (§6 item 1). `failed` is an attempt to open it, `peer` being where
     it receives. `turned_away` is a datagram that a socket with `LocalPort` 0 dropped (§6 item
     2), with the local and the sender's address and port. A send records nothing (§6 item 3).
   - A link records an event of a kind at once. For a minute after it, the link counts further
     events of that kind instead of recording them. When the minute ends, it records the last of
     them, with how many came as `repeats`, and waits twice as long before it records the next,
     up to an hour. A minute without one ends the doubling: when the last of them came a minute
     or more before the wait ended, or none came, the next is recorded at once again. So a link
     that keeps failing, or a client that knocks all night, leaves some thirty events of a kind,
     not thousands. The other events of the store, faults included, keep their room.
   - When the program stops or restarts, or an online change removes the block, the link records
     at once what its connection did since the last scan, and for a server the clients its port
     turned away since then (§5 item 1), the last event of each kind that it counted, with its
     `repeats`, and then `closed` for a connection still open, so nothing is lost: a connection
     that opened, or that the peer ended, after the last scan is recorded as it was. The runtime
     takes those events in the same step in which it closes the connection, here and when the
     program closes it or changes its address, so that none comes between. A server that the
     program switches off or moves records the clients turned away from its old port before its
     `closed`.
   - For example, a peer that goes away for a night leaves `closed` (`PeerSilent`), `failed`
     (`NoAnswer`) and, in the morning, `connected` with the night's `attempts` and `down_ms`.
   - Each event has the members `link`, `event`, `local`, `peer`, `address`, `error` (the
     `ErrorID` name), `text` (the `LastError`), `attempts`, `down_ms`, `open_ms`, `bytes_in`,
     `bytes_out` and `repeats`, as they apply, and `time_ns`, the logical time of the scan at whose
     start the runtime recorded it, or of the stop or the restart at which it recorded it. `peer` is
     the address and port that the connection reached, or for `failed` the block's `Host` and
     `Port` (for a server, where it listens).
   - When `Host` is a name, `failed` also gives `address`: the address the name resolved to and
     the port, that the attempt tried last and whose failure it records. An attempt that tried no
     address, such as one to a name that does not resolve or whose addresses the lists do not
     allow, gives none.
     For example `{"type": "socket", "link": "tcp:Main.Logix.Client", "event": "closed", "local":
     "10.0.0.2:50312", "peer": "10.0.0.5:44818", "error": "PeerSilent", "text": "10.0.0.5:44818
     (EtherNet/IP) answered nothing for 45 s (os error 110)", "open_ms": 8013000, "bytes_in":
     1200512, "bytes_out": 380226, "time_ns": 8016000000000}`.
3. **The traffic:** each block always keeps its latest traffic, so the bytes of a fault are there
   when the engineer looks, without a capture set up beforehand.
   - It keeps the bytes it sent and received, in the pieces the runtime read and wrote. Each
     piece has its time (UTC, as the runtime's clock reads it), its direction and the cycle it
     belongs to: the number of the scan that ran when the runtime read or wrote it, or, between
     two scans, the number of the next one, as a cycle trace numbers its cycles (specification
     11). A UDP socket's piece is a datagram, one without bytes too, with the address and port it
     came from or went to; a datagram that a socket with `LocalPort` 0 dropped is none (§6 item
     2). Its connections' events sit in their place among them, with the members of item 2:
     - each opening and end of a connection, even while the link counts them instead of
       recording them (item 2), so that each connection's bytes lie between its own opening and
       end, as a device that opens a connection for each request shows;
     - the link's other records, as it records them: failed attempts, a server's listening and
       the clients its port turned away, none of which carry bytes, so that a night of failed
       attempts or of a client that keeps knocking does not displace the bytes of the fault. A
       record that counts openings or ends (`repeats`) is not in the traffic, which holds each of
       them.
   - The runtime adds what a block's connection did to the block's traffic before each scan, in
     the order it happened, so a piece is in the traffic from the next scan on. A client that a
     server's port turned away sits in its place among the bytes of the connection of the block
     that records it (§5 item 1). While the debugger holds the program, the pieces wait for the
     scan after it; a stop adds them at once, as it records the events (item 2), and so does
     an online change for the blocks that it removes (specification 44 NX-28).
     - What waits is bounded as the traffic is. Once what waits for a block holds what its
       traffic keeps, on a computer 4,096 pieces or 64 KiB of bytes, the block's connection makes
       no new attempt, and its port takes no client and makes no new attempt to listen, until a
       scan takes it. A client that comes meanwhile waits for that scan.
     - An open connection meanwhile reads no more than the block may leave untaken (§4 item 3).
       Nothing that waits is dropped, so every event still reaches the block and its link.
   - A computer keeps the newest 64 KiB of bytes for each block, and at most 4,096 pieces, its
     events among them, the newest displacing the oldest. A chip keeps what its chip file gives
     each block (specification 34 Appendix H), which the chip step specifies (§10 item 2).
   - The traffic stays after the program stops, so that the bytes of the fault that stopped it
     can be read. A block found at the same path when the program starts again, or after an
     online change, continues its traffic. The traffic of a block that is no longer in the
     program is dropped then.
   - Devices & Connections shows a link's traffic as a list: time, direction, length, and the
     bytes in hexadecimal and as text. It reads the list and saves a capture through
     `trust-lsp.devicesTraffic` (specification 25 §5.15).
   - `comm.traffic` (Engineer) `{"link": "<name>"}` answers the kept traffic, oldest first, as
     `{"pieces": [...], "next": <n>}`.
     - A piece is `{"seq": <n>, "time_us": <t>, "cycle": <c>, "direction": "in" or "out",
       "data": "<base64>"}`, a UDP socket's with `"peer": "<address>:<port>"`, where its datagram
       came from or went to, or an event `{"seq": <n>, "time_us": <t>, "event": {...}}` with the
       members of item 2. `time_us` counts microseconds since 1970 (UTC). An event's time is
       when the connection did what it records; for an event that the program or a stop causes,
       such as `closed` without a cause, it is when the runtime noted it. A record that counts
       repeated events has the time of the last of them, which it records; as it comes when the
       link's wait ends (item 2), its time may be earlier than that of the pieces before it.
     - The runtime numbers the pieces of all blocks from one count, in the order it keeps them, so
       each number is larger than every number it gave before. A block's numbers need not follow
       each other, and a client that follows a block's traffic never takes a new piece for one
       it read, even after the block's traffic was dropped and began again.
     - With `"after": <n>`, it answers only the pieces after piece `n`, so that a client follows
       the traffic as it comes. `"lost": true` says that pieces after `n` were displaced before
       the request.
     - An answer holds at most 256 pieces, whose bytes add up to at most 4,096, the part that
       `trace.read` answers (specification 11); a longer piece comes alone. `next` is the last
       piece it holds, or, when it holds none, `after`, or 0 without it.
     - A name that no TCP or UDP block of the program has as its link is refused: `no traffic for
       '<name>': no TCP or UDP block has this link`.
   - With `"format": "pcapng"`, it takes the traffic kept at that moment as a pcapng file and
     answers `{"capture": <id>, "bytes": L, "sha256": "..."}`. `{"capture": <id>, "offset": o}`
     answers the file's bytes in parts, as `trace.read` answers a trace's. The runtime keeps its
     latest capture only, and refuses a part of one before it: `no capture <id>: the runtime keeps
     its latest capture only`.
     - The runtime sees bytes, not the network's packets, so the file is rebuilt from the pieces.
       Each piece becomes a packet of the block's protocol, a TCP segment or a UDP datagram,
       between the two ends of the connection it went on: the block's address and port and its
       peer's. A piece longer than one IPv4 packet carries becomes several, one after the other.
     - The file is one section with one interface of raw IPv4 packets (`LINKTYPE_RAW`), named
       after the link, whose times count microseconds since 1970 (UTC). Each packet says whether
       it came in or went out, and its IPv4 and TCP checksums are right.
     - The TCP segments are numbered by the bytes each way, each connection apart: from its SYN,
       or from 1 each way when the traffic no longer holds its opening. Wireshark therefore
       reassembles the stream and decodes the protocol in it, such as EtherNet/IP, S7
       communication, ADS or Modbus TCP.
     - Each event that a connection's packets show becomes those packets, with the event as the
       comment of the first:
       - an opening: the SYN, the SYN-ACK and the ACK, the SYN from the block's end for a client
         and from the peer for a server;
       - a close: a FIN, from the block's end when the block or a stop closed the connection, or
         from the peer when the peer closed it;
       - a reset: the peer's RST;
       - a refused attempt: its SYN and the peer's RST; an attempt without an answer, or to a host
         that cannot be reached, its SYN alone. The record of an attempt gives neither the address
         nor the port of the block's end, so these packets have address 0.0.0.0 and port 0 there.
         An attempt to a host named by its name has them at the address its record gives
         (`address`, item 2); one that tried no address shows no packet;
       - a client that a server turned away (§5 item 1): its opening and the server's FIN.

       Any other event, such as a name that does not resolve or a peer that fell silent, is a
       comment on the next packet, or on the file's section header when none follows. So is a
       record that counts repeated events (`repeats`, item 2), such as failed attempts: it comes
       when the link's wait ends, after the bytes that came meanwhile, so packets for it would be
       out of place.
     - A UDP socket's datagram becomes one UDP datagram between the socket's address and port and
       the datagram's sender or receiver, whole, since an IPv4 packet carries 65,507 bytes of it;
       its IPv4 and UDP checksums are right. A socket on every interface has the address 0.0.0.0
       at its end, since the runtime does not see which of its addresses a datagram used. UDP has
       no opening or close, so each of a UDP socket's events is a comment.
     - The runtime writes the file; Devices & Connections only saves it.
   - `trust-runtime ctl traffic <link> [--pcapng [<file>]]` prints the list, a piece per line:
     its number, its time in UTC with microseconds, its cycle, `in` or `out`, for a UDP socket's
     datagram `from` or `to` and its peer, its length, and its bytes in hexadecimal and as text, a
     byte outside printable ASCII as `.`; an event as its number, its time and its members. With `--pcapng`, it takes a capture, reads it part by part,
     checks each part's CRC-32 and the file's SHA-256, and writes the file. The file is by default
     `traffic-<UTC date and time>.pcapng`, named as `trust-runtime ctl record` names a trace
     (specification 11).
   - Who sees the bytes:
     - The traffic may hold passwords that a protocol sends. So only the Engineer role reads it,
       and the runtime keeps it in memory only.
     - The bytes a program receives are also in its buffers, which every client that reads
       variables reads (`variables.read`, Viewer). They are also in the cycle traces that record
       them (§11), as any variable is.
     - A protocol whose secrets must not show there needs TLS (§13).
4. **A diagnosis:** `comm.diagnose` (Engineer) `{"link": "<name>"}`, `Test` in Devices &
   Connections (specification 25 §5.13), and `trust-runtime ctl diagnose <link>` test a block's
   link step by step. They report each step with its result and how long it took, and end with
   one sentence that names the cause.
   1. The name: the addresses a host name resolves to and how long that took, or why it could
      not.
   2. The list: the `[runtime.sockets]` entry that allows the address, or the entry to add.
   3. The route: the local address that reaches the host, or that none does.
   4. The port: a test connection, closed at once. It connects, is refused, gets no answer within
      the block's `Timeout`, or finds the host unreachable. UDP has no connection to try, and the
      report says so.
   5. The block's own connection: open since when, when bytes last went each way, the keep-alive,
      and the link's counters (item 7).

   - Steps 3 and 4 run only for an address the list allows, so a diagnosis reaches nothing that a
     block could not.
   - A `TcpServer` has no host to test. Its diagnosis gives the `listen` entry, whether the port
     is held, and its client, if it has one.
   - The diagnosis never touches the block's own connection.
   - It tests the address that the block's link shows in Devices & Connections (specification 11
     §6.8.1a), as the program's last scan left it, or the program's stop: a client's `Host` and
     `Port`, or a server's `LocalHost` and `Port`, with the block's `Timeout` and `KeepAlive`. A
     block switched off shows no address, and has step 5 alone.
   - A client's steps 1 to 4 follow its attempt (§3 item 2, §4 item 1), and end, as it does,
     within the block's `Timeout`, the four together:
     - Step 1 runs for a `Host` that is a name, and only when the list could allow the name,
       since an attempt resolves no other. It resolves the name to IPv4 addresses, as an attempt
       does, and gives them in the order the name servers gave them.
     - Step 2 gives the entry of `connect` that allows the address, or each address the name
       resolved to, as `runtime.toml` writes it; for a name that did not resolve, the name entry
       that allows it. For what it refuses, it gives the §7 text. Step 2 is left out for a name
       that did not resolve and that no name entry allows, since only its addresses could be
       checked.
     - Steps 3 and 4 take the addresses the list allows, in that order, as an attempt tries them:
       step 3 finds each one's route, and step 4 tests each one that has a route until one
       accepts the test connection or `Timeout` has passed, which leaves the addresses after it
       untested, as it ends an attempt. Step 3 asks the computer which of its own addresses it
       would send from, which sends nothing on the network.
     - While the block's own connection is open, steps 3 and 4 take the address it reached, and
       step 4 makes no test connection: a device that serves one connection at a time could
       refuse it, or drop the block's. Its result is then `not tested: the block's connection to
       <peer> is open`, which does not fail.
     - The test connection never overlaps the block's own attempts. A diagnosis that starts while
       the block attempts waits for that attempt to end, which it does within the block's
       `Timeout` (§4 item 1). The block's next attempt then waits until the diagnosis ends. Two
       diagnoses of one block run one after the other. A restart of the resource, or its stop and
       start, does not end that wait: the block found again waits for a diagnosis that still runs.
     - A connection that opened after the scan the link shows counts as open: step 4 makes no
       test connection, and step 5 gives the address it reached and since when, with the
       counters as that scan left them.
   - A client's results, with a well-known port's protocol after the port as §7 item 1 gives it.
     A step that took several addresses gives each one's result, joined by `; `:
     - `name`: `plc7.plant.local resolves to 10.0.1.7, 10.0.1.8`, or the §7 text of
       `CannotResolve`, then after a colon the reason: the name servers' own, or `no IPv4
       address` for a name that resolves to IPv6 addresses only.
     - `list`: for an address, `allowed by "10.0.1.0/24:102"`; for a name that resolved, each
       address, `10.0.1.7 allowed by "plc7.plant.local:102"`, or `10.0.1.8 in no entry`; for a
       name that did not resolve, `allowed by "plc7.plant.local:102"`. A refusal is the §7 text
       of `NotAllowed` that an attempt gives, which names the entry to add; for a name none of
       whose addresses is allowed, it follows them.
     - `route`: `10.0.1.7 from 10.0.1.2`, the local address, or `no network of this computer
       reaches 10.0.1.7`, with the operating system's code.
     - `port`: `10.0.1.7:102 (S7 communication) accepted the test connection`, or the §7 text
       that an attempt gives for the same failure: `connection refused by …`, `no answer from …
       within <Timeout>`, `no route to …` or `network unreachable for …`.
     - `connection`: what the block's own connection is, then the counters. An open connection is
       `open since <UTC> to <peer>`, then `last in <UTC>` and `last out <UTC>` once bytes went
       that way, and `keep-alive <KeepAlive>`, or `no keep-alive` for `T#0s`, joined by `, `.
       One that is not open is the link's state (§9) and its `Detail` joined by ` · ` (`Failed ·
       10.0.1.7:4001, attempt 37, next in 4 s`), or `Disabled` for a block switched off, or `the
       program stopped`; then its latest error, if it has one. The counters are `<n>
       connections, <n> failures, <bytes> in, <bytes> out`, the words singular for 1, the bytes
       in the units of `Detail` (§9). The parts are joined by `; `.
   - A step fails when its result is not what a working link gives: a name that does not
     resolve, a list that refuses every address, no route to any address, no address that
     accepted the test connection, and a block's own connection that is not open, which includes
     a block switched off and a stopped program's block. After a failed step 1, 2 or 3, the steps
     that test the network do not run; step 5, which tests nothing, does.
   - The cause is the first failed step's, in one sentence; `<n>` is how long the test
     connection took and `<protocol>` the port's protocol in parentheses:
     - `name`: `<Host> does not resolve: <the reason>.`, or `The name servers did not answer for
       <Host> within <Timeout>.`
     - `list`: `[runtime.sockets] connect does not allow <Host>:<Port>; add "<Host>:<Port>" to
       it.`, `<address> is a broadcast address; name it in [runtime.sockets] connect.`, or
       `<address> is no address to reach.`, as the §7 text that the step gives. A `Host` that is
       no IPv4 address and no host name, such as the mistyped `10.0.0.256`, has no entry to add,
       since `runtime.toml` would refuse it (§3 item 4): `<Host> is no IPv4 address or host name,
       so no entry of [runtime.sockets] connect can allow it; correct the block's Host.`
     - `route`: `No network of this computer reaches <address>: check its cable or Wi-Fi, its
       address and network mask, and its gateway.`
     - `port`: `Nothing listens on port <port> <protocol> of <address>: the host refused the test
       connection in <n> ms.`, `<address> did not answer on port <port> <protocol> within
       <Timeout>: the host is off, its address is wrong, or a firewall drops the connection.`, or
       `<address> cannot be reached: <the port step's result>.`, for the last address it took.
     - `connection`: `The block is switched off.`, `The program is stopped.`, or `The port
       accepts a test connection, but the block's own connection is not open: <its latest
       error>.`, or without one `… is not open yet.`
     - No failed step: `The link works: its connection to <peer> is open.`
   - A server's steps are `list`, `port` and `connection`; it tests nothing on the network:
     - `list`: `allowed by 2000` or `allowed by "192.168.10.5:2222"`, the entry of `listen` as
       `runtime.toml` writes it, or the §7 text of `NotAllowed` that the block gives.
     - `port`: `listening on port 2000 of every interface`, or `of 192.168.10.5`, while the link
       is `Connecting` or `Connected`, which a server is only while its port listens (§9); or,
       while it is `Failed`, its latest error, such as `port 2000 is in use`. It makes no test,
       since a listener of its own would take the port from the block. A stopped program's
       server has no `port` step, since the stop closed its port.
     - `connection`: an open connection as a client's, `open since <UTC> to <its client>`, or
       `waiting for a client`, which does not fail, then the counters.
     - The cause is the first failed step's:
       - `list`: `[runtime.sockets] listen does not allow port <Port>; add <Port> to it.` for an
         empty `LocalHost`, `[runtime.sockets] listen does not allow <LocalHost>:<Port>; add
         "<LocalHost>:<Port>" to it.` for an address, and for any other `LocalHost` the step's
         §7 text as a sentence, its first letter a capital: `Not allowed: LocalHost 0.0.0.0 is
         no address of this computer; leave LocalHost empty for every interface.`
       - `port`: `The block cannot listen on port <port>: <its latest error>.`
       - `connection`: `The block is switched off.` or `The program is stopped.`
       - No failed step: `The server listens on port <port>; it serves <client>.`, or `The
         server listens on port <port>; no client is connected.`
   - A UDP socket's steps are `name`, `list`, `route`, `port` and `connection`. It tests the route
     alone on the network, and its socket stays as it is:
     - `name` and `route` take its `RemoteHost` and `RemotePort` as a client's take its `Host` and
       `Port`, and end within 5 s together, as a send's resolution does (§6 item 3). A socket
       without a `RemoteHost` has neither.
     - `list` gives what a server's gives for its `LocalHost` and `LocalPort`, or `LocalPort 0
       needs no entry`, or for such a socket the §7 text of its refused `LocalHost`; then, after
       `; `, what a client's gives for its `RemoteHost` and `RemotePort`. When the scans last
       showed that its `RemoteHost` and `RemotePort` are a sender it keeps (§6 item 3), that part
       is `answers 10.0.1.7:61234, which sent a datagram` with the sender's address and port, and
       does not fail; `route` then takes that address.
     - `port`: `not tested: UDP has no connection to try`, which does not fail, once the steps
       before it passed.
     - `connection`: an open socket is `open since <UTC> on every interface, port 5005` (or `on
       192.168.10.5, port 5005`), then `last in <UTC>` and `last out <UTC>` as a client's. One
       that is not open is as a client's. The counters end with `<n> datagrams dropped` (§8 item
       7).
     - The cause is the first failed step's: for `name`, `route` and the part of `list` for
       `RemoteHost`, a client's; for the part of `list` for `LocalHost` and `LocalPort`, a
       server's; for `connection`, `The block is switched off.`, `The program is stopped.`, or
       `The socket is not open: <its latest error>.`, or without one `The socket is not open
       yet.`
     - No failed step: `The socket is open on every interface, port 5005.`, or `on <LocalHost>,
       port <port>.`
   - For example: "Nothing listens on port 102 (S7 communication) of 10.0.1.7: the host refused
     the test connection in 1 ms."
   - `comm.diagnose` answers `{"steps": [{"step": "name", "result": "...", "ok": true, "ms": <n>},
     ...], "cause": "..."}`, with those of the steps `name`, `list`, `route`, `port` and
     `connection` that apply, `ms` in whole milliseconds. A name that no TCP or UDP block of the
     program has as its link is refused: `no block for '<name>': no TCP or UDP block has this
     link`.
   - `ctl diagnose` prints a line per step, its name, `ok` or `failed`, its time and its result in
     columns, then the cause. It ends with 0 when no step failed and 1 otherwise. It waits up to
     3 minutes for the answer: the steps end within the block's `Timeout`, and an operating
     system gives up a connection or a name well within that.

     ```text
     $ trust-runtime ctl diagnose tcp:Station.Scale
     name        ok        3 ms  scale.plant.local resolves to 10.0.1.7
     list        ok        0 ms  10.0.1.7 allowed by "10.0.1.0/24:4001"
     route       ok        0 ms  10.0.1.7 from 10.0.1.2
     port        failed    1 ms  connection refused by 10.0.1.7:4001 (os error 111)
     connection  failed    0 ms  Failed · scale.plant.local:4001, attempt 37, next in 4 s; connection refused by scale.plant.local:4001 (os error 111); 0 connections, 37 failures, 0 B in, 0 B out
     Nothing listens on port 4001 of 10.0.1.7: the host refused the test connection in 1 ms.
     ```
5. **Before the program runs:** the language server and `trust-runtime build` warn when the
   project's `runtime.toml` does not allow a block's address, naming the entry to add. The
   warning is the sentence `ctl diagnose` gives as the cause of that refusal (item 4), with the
   code `sockets`.
   - They check an address written as literals, in the block's call or in its instance's initial
     values: a client's `Host` and `Port`; a server's `LocalHost` and `Port`; and a UDP socket's
     `LocalHost`, `LocalPort`, `RemoteHost` and `RemotePort`. A block that extends one of these
     blocks is checked as the block it extends.
   - Each call of a block is checked with the inputs it gives. For an input it does not give,
     they take the instance's initial value, or else the input's declared initial value.
   - They read those initial values only for an instance that a variable holds itself, in a
     program, a function, a method or a global list. Elsewhere the initial value may come from
     another declaration, so a call is checked only with the inputs it gives: for an array
     element, a member of a function block or a class, a parameter, an external variable, and a
     variable whose name the path of a `VAR_CONFIG` entry holds (specification 02 §3.5).
   - A call that gives an input by its position, without the input's name, is not checked.
   - A call is checked when each part of the address is a literal there. A client's `Host` and
     `Port` must both be written, since the declared `''` and `0` are no address. A server's
     `Port` must be written; its `LocalHost` may be left empty, which means every interface (§5).
   - A UDP socket's two addresses are checked each on its own: its `LocalHost` and `LocalPort` as
     a server's `LocalHost` and `Port`, where a `LocalPort` of 0 needs no entry (§6 item 1), and
     its `RemoteHost` and `RemotePort` as a client's `Host` and `Port`. When the lists refuse
     both, the warning is the refusal of `LocalHost` and `LocalPort`, which `ctl diagnose` gives
     as the cause (item 4).
   - They do not resolve names. So they give no warning for a host name when an address or a
     network entry names the same port.
   - A project without `runtime.toml` gets none of these warnings: no file names its lists.
   - The language server shows each warning at the call. It reads the `runtime.toml` of the
     nearest folder above the source that holds one, as the file is saved, which is the file the
     build and the runtime read, and checks the sources again when that file changes on disk
     (`workspace/didChangeWatchedFiles`, specification 14 §7.6.4). It checks each source as it
     is open, with the declarations of its project's other files.
   - `trust-runtime build` prints each on a line of its own as it prints an error of the
     sources, `<file>:<line>:<column>: warning[sockets]: <message>`, and lists it among its issues
     in JSON (`--json`), from the call's first token to its last (specification 11 §6.8.1d).
   - They are warnings. The build goes on and the program runs; the block is refused until the
     list allows its address (§7).
   - An address the program computes is checked when the block uses it (§3).
6. **A dead connection shows within 45 seconds:**
   - A TCP connection that has carried nothing for `KeepAlive` is probed. `KeepAlive` is 30 s
     unless the block gives another, counted in whole seconds, rounded up, and at most 32,767 s,
     the largest Linux takes; `T#0s`, or a negative time, sends no probes. A connection keeps the
     `KeepAlive` its block gave when it opened, so a changed `KeepAlive` applies from the next one.
   - When its peer has answered nothing 15 s later, the connection is lost with `PeerSilent`.
   - A connection whose sent bytes its peer has not acknowledged for `KeepAlive` plus 15 s, or for
     45 s when it sends no probes, is lost the same way.
   - Either way its peer answered nothing for that limit, which `PeerSilent`'s text gives (§7).
     An operating system reports both as a timeout of the connection; Windows reports probes that
     went unanswered as `WSAENETRESET` (10052), which is `PeerSilent` too.
   - A computer sets these limits in its operating system's TCP options.
     - The keep-alive: `KeepAlive` idle, 5 s between probes, and 3 probes. A Windows before
       Windows 10 version 1703 has no setting for the number of probes and sends 10, so there a
       peer that answers no probe shows 50 s after `KeepAlive`.
     - The limit for unacknowledged bytes: `TCP_USER_TIMEOUT` on Linux, `TCP_MAXRT` on Windows
       and `TCP_RXT_CONNDROPTIME` on macOS. Linux applies it also to a peer that keeps its
       receive window shut, taking no bytes, for that long.
   - A chip sets its network's keep-alive interval to `KeepAlive` and its timeout to `KeepAlive`
     plus 15 s (45 s without probes), which bounds both.
   - Left to its own defaults, an operating system notices an idle dead connection after two
     hours, or never, and a busy one only after many minutes.
7. **Counters:** each link counts its connections, its failures, the bytes each way and the
   datagrams it dropped (§3 item 3), and notes when bytes last went each way. Devices &
   Connections and the diagnosis show them, and the link's `Detail` sums them up (§9).
   - A connection counts as it opens; a server counts the connection of each client it serves,
     not a client its port turned away (§5 item 1).
   - A failure is what makes the link `Failed` (§9): each attempt that failed, a refused address
     among them (§3), and each end of a client's connection that neither the block nor the
     runtime made, which item 2 records as `closed` with a cause. A server whose client leaves
     listens again (§5 item 2), which is no failure, so its failures are its failed attempts to
     listen. A refused send is no failure, as it is no attempt (item 2).
   - A UDP socket's connections are the times its socket opened, its failures its failed attempts
     to open it and each close of its socket that neither the block nor the runtime made, and the
     datagrams it dropped those of §6 item 2. A send that fails counts nothing (§6 item 3). The TCP
     blocks drop no datagram.
   - The bytes are those of the pieces its traffic gets (item 3), so they add up what each of its
     connections carried. The time of the latest piece each way, as the runtime's clock reads it
     in UTC, is when bytes last went that way.
   - They count from the program's start. An online change that keeps the block keeps them. When
     the program stops, they take in what its connections did since the last scan, as its records
     and its traffic do (items 2 and 3), and then stay until the program starts again, when they
     start again from 0, as the block's outputs do.

## 9. Each block is a link

Each block is a link of specification 42. Its name is its kind and the instance path the debugger
gives it:
- `tcp:<path>` for a `TcpClient`, for example `tcp:Main.Logix.Client`;
- `tcp_server:<path>` for a `TcpServer`;
- `udp:<path>` for a `UdpSocket`.

Its state:

| State | When |
|---|---|
| `Disabled` | `Enable` is FALSE |
| `Connecting` | the block resolves, connects or, as a server, listens without a client (§5 item 3) |
| `Connected` | the connection is open; for a `UdpSocket`, the socket is open |
| `Failed` | after a failed attempt, a lost connection or a refusal (§3), until it connects again |

- Its latest error is `LastError` (§7).
- Its `Detail` sums up the link:
  - connected: the address and port the connection reached, how long it has been open, and the
    bytes it carried each way, for example `10.0.0.5:44818, open 2 h 13 min, 1.2 MB in, 380 kB
    out`;
  - connecting, its first attempt underway: the block's `Host` and `Port`, for example
    `10.0.0.5:44818`;
  - failing: the block's `Host` and `Port`, the failed attempts since the connection was last
    open, since `Enable` went TRUE or since `Host` or `Port` changed, and when the next attempt
    comes, for example `10.0.0.5:44818, attempt 37, next in 4 s`. Right after a lost connection,
    before an attempt failed, the attempts are left out: `10.0.0.5:44818, next in 5 s`. Once the
    next attempt is due, `next in` gives way to `trying again`, or, while the attempt waits for
    the program (§4 item 3), to `10.0.0.5:44818, 120 B of the last connection wait for the
    program`;
  - a server without a client: where it listens, for example `listening on every interface,
    port 2000` or `listening on 192.168.10.5, port 2000`, and as for a client's block the bytes
    that its last client left and the program has not taken; with a client, the client's address and
    port as for a connection; failing to listen, where it listens in place of `Host` and `Port`,
    for example `every interface, port 2000, attempt 3, next in 4 s`;
  - a UDP socket that is open: where it receives, with the port the network chose for
    `LocalPort` 0, how long its socket has been open, the bytes of its datagrams each way, and,
    once the link dropped datagrams (§6 item 2), how many since the program started, for example
    `every interface, port 5005, open 5 s, 120 B in, 40 B out, 3 datagrams dropped`; opening, where
    it receives, `every interface, port 5005`; failing as a server, `every interface, port 5005,
    attempt 3, next in 4 s`;
  - switched off: nothing.
  - A time is given in its two largest units of `d`, `h`, `min` and `s`, rounded down, and
    without the smaller of the two when that is 0: `0 s`, `45 s`, `12 min 5 s`, `2 h 13 min`,
    `3 d`. The time until the next attempt is first rounded up to the second, so that it reads at
    least `1 s` until the attempt is due.
  - Bytes are given in whole `B` below 1,000, and otherwise in the largest of `kB`, `MB` and
    `GB`, each 1,000 of the one before, of which there is at least 1, rounded down, with one
    decimal below 10: `999 B`, `1.0 kB`, `9.9 kB`, `380 kB`, `1.2 MB`.
- `Comm.Link`, its alarm, the link faceplate and Devices & Connections therefore show each block
  like any other link.
- `Comm.Link`'s `Enable` and `Test` do not reach these links, as they do not reach client
  connections (specification 42 §4 items 6 and 7). The block's own `Enable` switches it, and the
  diagnosis (§8 item 4) tests it.

## 10. Every runtime

**Specification 52.** Its steps 3 and 4 rewrite items 1 and 2: the runtime's communication scheduler runs the Comm library's operation on a computer's worker and in a chip's network poll (RC-21), on the runtime's `net` (RC-12, RC-17).

1. **A computer** (Linux, Windows, macOS) does the network work on a worker thread of the
   runtime.
2. **A chip** does it with its network (`trust-platform-net`), which it polls between the scans,
   as for its Modbus TCP and MQTT drivers (specification 34).
   - **Sockets:** the chip has a fixed number of sockets for the blocks, which its chip file gives
     (specification 34 Appendix H), each with 2 KiB buffers each way. It reserves their memory when
     it starts, so a program's blocks take no memory at run time.
     - An open `TcpClient` or `UdpSocket` takes one socket.
     - A listening `TcpServer` takes one, which becomes its client's connection.
     - While every block on a port has a client, one more socket listens on that port to turn
       away the next client (§5 item 1).
     - A block that finds no free socket reports `NoFreeSocket`.
   - **Unreachable hosts:** the chip learns of a router's unreachable reports through a raw ICMP
     socket of its network. So it reports `Unreachable` as a computer does.
   - **Names:** they resolve through the DNS servers of the chip's address, DHCP's or
     `device.toml`'s, as for its MQTT driver (specification 34).
   - **No network:** on a chip without one, every block reports `NoNetwork`.
   - **Its records:** the chip takes the lists of §3 from its deployment record. The chip step
     specifies that section in specification 34 §5.1.1, and the chip file's sockets and traffic
     in Appendix H, before it is built.
3. **Only speed, memory and the operating system's codes differ.** The rules of §3 to §9 are the
   same on every runtime: keep-alive, events, traffic, diagnosis and the control protocol's
   requests included.
   - A chip moves at most its sockets' 2 KiB each way between two scans, so a large buffer fills
     over more scans there.
   - A chip has as many sockets as its chip file gives, and keeps less traffic (§8 item 3).
   - Only a computer's texts end with an operating system's code (§7 item 2).

## 11. Record and replay

The runtime's writes into the blocks are changes of the cycle they precede, from source 8, a link
(specification 48 Appendix C, C.6).
- Each output whose value it changes is a change of kind 1, a variable's write. The runtime writes
  every output in each scan that follows a call; an output it writes with the value it already
  holds changes nothing, and the trace keeps nothing of it.
- The bytes it writes into `RxBuffer` are one change of kind 8, a write of part of a variable: the
  path of the variable that the block's reference names, as the debugger names it, its type's
  name, the offset 0, and the bytes written. That variable is the array of bytes that starts where
  the reference points and holds its extent, such as `P1.Rx`, `P1.Frame.Data` or `P1.Rows[2]`; one in
  a method's `VAR_STAT` has the path of specification 44 §5.7, `P1.Cell.__STAT::Station::Run::Rx`. A
  buffer that lies deeper than a path leads, more than 32 steps inside its variable, has none, and the
  recording keeps nothing of its bytes.
- A `UdpSocket` is recorded the same way: the bytes of the datagram it writes, cut to the buffer
  (§6 item 2), are the one change of kind 8, and a datagram without bytes makes none. `Received`,
  `Truncated`, `FromHost` and `FromPort` are outputs like the others, so a datagram without bytes
  shows as the change of `FromHost` and `FromPort` alone.
- The runtime's writes into `Comm.Link` blocks are recorded the same way (specification 42 §4
  item 10).

A replay writes them back at their cycles, so the program receives the same bytes in the same
scans. A replay has no network: its sends go nowhere. A cycle whose changes outgrow the room a
trace has for one cycle ends the recording `memory_full`, as for every change (specification 48
RU-59, "Memory"). On a computer, that is a cycle whose changes pass 64 KiB.

## 12. The guide and the tests

1. **The guide:** the Comm library's guide (`docs/guides/COMM_LIBRARY_GUIDE.md`) gets a chapter
   for each block and a chapter on fault tracing, each with runnable examples.
   - A test compiles and runs every example, as `libraries/README.md` requires. The TCP client's
     example talks to a server that the test starts.
   - The fault-tracing chapter shows a refused connection, a missing `[runtime.sockets]` entry and
     a peer that falls silent, as `LastError`, the events, the traffic and the diagnosis show each.
   - The guide maps each block to the brands' blocks (§2), for engineers who come from them.
   - Example projects in `examples/communication` teach the blocks step by step, each README as
     specification 25 §3.5 sets it out, with the real output of a run. Each runs with
     `trust-runtime` alone, its device simulated by a block of the same project, and a native test
     runs it as its README does. `tcp_client` is a weighing station whose `TcpClient` asks a scale
     for its weight, a reading that comes in two parts, and that loses the scale and finds it
     again: the causes, the retries, the link's alarm and the events (§4, §7, §8 item 2, §9).
     `udp_socket` is a tank whose level transmitter answers a request datagram with its reading:
     a `UdpSocket` on port 4001 asks every second, a second `UdpSocket` of the project plays the
     transmitter on port 4002 and answers to the address and port the request came from, and the
     program shows the reading and where it came from, and says that the level is unknown after 3 s
     without a reply, which the link does not (§6 item 3): the datagrams, the traffic with each
     datagram's peer, the events and the diagnosis (§6, §8 items 2 to 4, §9).
     - `connect` names the transmitter's port 4002 alone: the transmitter's answer goes to the
       sender of the request, which needs no entry (§6 item 3). So the asking socket gets its
       answer on a port that the network chooses for `LocalPort` 0 too, which the README tries.
       A transmitter that answers another port than the sender's fails with `NotAllowed`, which
       the README shows.
2. **Native tests of the runtime.** Each takes its expected values from this specification and
   names the rule it holds. None needs the rights of an administrator.
   - **Exchange:**
     - a `TcpClient` connects to a server the test runs, sends 10 bytes, and receives the 10 bytes
       the server echoes, in order, its `Received` values adding up to 10 (§4 items 1, 3 and 4);
     - a 4-byte `RxBuffer`, once all 10 bytes have arrived, receives them over three writes, 4, 4
       and 2, in order (§4 item 3);
     - a server that sends 10 bytes to each connection and closes it at once: a `TcpClient` with a
       4-byte `RxBuffer`, called more slowly than its `RetryTime`, receives the 10 bytes of every
       connection, in order, and connects again only then (§4 item 3);
     - a block the program does not call keeps its bytes and outputs, and its connection, until it
       is called; a block never called does not connect (§4 items 1 and 2);
   - **Sending:**
     - `Busy` rises in the call that sees the edge, holds while the send is in progress, and
       `Done` follows once (§4 item 4);
     - the refusals come in their order with their causes and texts: `SendBusy`, `NotConnected`,
       `NoBuffer` (a reference the test makes fail a check of §2 item 5), `TxLengthTooLarge`. A
       `TxLength` of 0 is done at once (§4 items 4 and 5, §7);
     - a `VAR_TEMP` given as a buffer reports `NoBuffer`, and the program runs on (§4 item 5);
     - `Enable` FALSE during a send ends it with `Aborted` (§4 item 1);
   - **Causes:**
     - a computer gives these with their `ErrorID` and text (§7): `NotAllowed`; `CannotResolve`, a
       name under `.invalid`, which never resolves (RFC 6761); `Refused`, a port nothing listens
       on; `NoAnswer`, on Linux, a listener whose queue of waiting connections is full, so that it
       drops new attempts; `ClosedByPeer`; `ConnectionLost`, a server that resets the connection;
       and `PortInUse`;
     - the runtime's translation of the operating system's errors gives `Unreachable` (no route,
       network unreachable), `PortDenied` (access denied to a port) and `Other`, fed each error
       the operating system names;
   - **Retry:** when the server stops, the block reads `Connected` FALSE, `Failed` and the lost
     connection, and connects again after `RetryTime` once the server is back (§4 item 1, §9);
   - **Events:**
     - an outage of 100 failed attempts with one cause leaves `closed`, `failed` and `connected`,
       the last with `attempts` 100 (§8 item 2);
     - 100 clients turned away within a minute leave two `turned_away` events, the second with
       `repeats` 99 (§8 item 2);
     - a refused attempt to `localhost` gives `address` 127.0.0.1 and the port, and an attempt to
       a name that does not resolve gives none (§8 item 2);
   - **Traffic:**
     - the traffic holds the bytes each way in order, with their cycles, and displaces the oldest
       beyond 64 KiB (§8 item 3);
     - `comm.traffic` answers the pieces in order, follows with `after`, and says `lost` when the
       pieces asked for were displaced (§8 item 3);
     - a connection's `connected` sits before its first bytes and its `closed` after its last, and
       the traffic can still be read after the program stopped (§8 item 3);
     - a device that opens a connection for each request, three times within a minute, leaves
       three `connected` and three `closed` in the traffic, each connection's bytes between its
       own, while the event store records the first of each kind and counts the others (§8 items
       2 and 3);
     - a record that counts failed attempts sits in the traffic when the link's wait ends, with
       the time of the last of them (§8 item 3);
     - a client turned away between two pieces of the recording block's bytes sits between them
       (§8 item 3);
     - while no scan takes what a block's connection did, a client that keeps reconnecting stops,
       and a port stops taking clients, once 4,096 pieces wait, and both go on once a scan takes
       them or closes the block (§8 item 3);
     - the pcapng file is read back by a reader the test writes from the pcapng specification. It
       holds the packets with the block's addresses and ports, the sequence numbers counting the
       bytes each way, and the events' packets and comments. A record that counts repeated events
       is a comment alone, and a refused attempt to a name has its SYN and RST at the address the
       name resolved to (§8 item 3);
     - a capture's parts follow on from offset 0 with their CRC-32 and add up to the file of its
       length and SHA-256, and a new capture takes the place of the one before (§8 item 3);
   - **Diagnosis** (§8 item 4):
     - it names a refusal, a missing answer and a missing entry at the right step, with the
       results and the cause that item 4 words;
     - it makes no test connection to an address the list does not allow, nor while the block's
       own connection is open, nor while the block attempts, and the block makes no attempt while
       the diagnosis runs;
     - a connection that opened after the scan the link shows counts as open;
     - of a name that resolves to two addresses, the first refusing, it tests both in order and
       the second accepts, and once `Timeout` has passed it leaves the second untested; steps 1
       to 4 end within `Timeout` together;
     - a server's steps give its entry, its port and its client, and test nothing;
     - `ctl diagnose` prints the steps and the cause and ends with 0 or 1, and a link that no
       block has is refused;
   - **Build:** the build and the language server warn about a literal address that
     `[runtime.sockets]` does not allow, and not about one it allows, a host name that an address
     entry's port might allow, or an address the program computes; a UDP socket's two addresses
     each on its own, its local one first; the language server checks again when `runtime.toml`
     changes (§8 item 5);
   - **Keep-alive:**
     - on Linux, the options the operating system reports back are those of §8 item 6 for
       `KeepAlive` values `T#30s`, `T#1500ms` (rounded up to 2 s) and `T#0s`;
     - the chip's network, run on the computer against a peer over a link that the test makes drop
       the peer's packets, loses the connection with `PeerSilent` within `KeepAlive` plus 15 s
       (§8 item 6);
   - **Online change:** a block that stays keeps its connection, receives nothing and reports no
     error until it is called again, and then receives the waiting bytes; the connection of a
     block that is gone is closed (§4 item 6);
   - **Replay:** a cycle trace of a program with a `TcpClient` replays without a network and gives
     the same bytes in the same cycles, the bytes as changes of kind 8 (§11);
   - **Allow-list:**
     - a name that no entry can allow is refused without a query to the resolver (§3 item 2);
     - a network entry does not allow its broadcast address (§3 item 1);
   - **Server:**
     - two `TcpServer` blocks on one port serve two clients, and a third client is closed at once
       with a `turned_away` event (§5 item 1);
     - a device that sends a telegram, closes and is back, several times between two scans: a
       server of one block receives every telegram, in order, and turns no connection away (§5
       item 1);
   - **UDP:**
     - a socket on a port `listen` allows takes a datagram from a socket the test runs, with
       `Received`, `FromHost` and `FromPort`, and its send reaches the test's socket as one
       datagram, `Busy` and `Done` following §4 item 4 (§6 items 2 and 3);
     - a datagram longer than `RxBuffer` is cut and `Truncated`, two datagrams arrive in two
       writes, and a write without a datagram clears `Received`, `Truncated`, `FromHost` and
       `FromPort` (§6 item 2);
     - a socket with `LocalPort` 0 drops and counts a datagram from a host `connect` does not
       allow and records it as `turned_away`, and takes a datagram from an address that a name
       entry's name resolved to for its send (§3 item 3, §6 item 2);
     - the refusals of a send come in their order with their causes and texts: `SendBusy`,
       `NotConnected`, `TxLengthTooLarge`, `DatagramTooLarge` above 65,507 bytes, `NotAllowed`
       for a host `connect` does not allow and for a broadcast address no address entry names; a
       refused send leaves the link `Connected` and records nothing (§6 item 3, §7);
     - a port `listen` does not allow fails with `NotAllowed`, and a port another socket holds
       with `PortInUse`; a `LocalHost` of `0.0.0.0` is refused with `LocalPort` 0 too (§6 item
       1);
     - an answer: a socket on a port `listen` allows takes a datagram from the test's socket,
       whose address and port no entry of `connect` names, and its send to the datagram's
       `FromHost` and `FromPort` reaches the test's socket; a send to another port of that host
       fails with `NotAllowed`, and so does a send to that sender after a change of `LocalPort`
       opened the socket anew; a socket keeps the newest 64 senders, each once (§6 item 3);
     - a change of `LocalPort` closes the socket with `closed` and opens it on the new port with
       `connected`, and `Enable` FALSE closes it (§6 item 1, §8 item 2);
     - an online change keeps the socket of a block at the same path (§6 item 4);
     - the socket the runtime opens has the operating system's broadcast option set, which a send
       to a broadcast address needs (§6 item 1);
     - a cycle trace of a program whose `UdpSocket` takes three datagrams, the first of 6 bytes for
       a buffer of 4, the second of 2 bytes and the third without bytes, holds the bytes of the
       first, cut to 4, and of the second as changes of kind 8, and the outputs that change as
       changes of kind 1, in the cycle that takes each datagram and in the next; a replay without a
       network gives the same bytes and outputs in the same cycles, and a program that answers a
       datagram sends nothing in it (§6 item 2, §11);
     - the traffic holds each datagram with its peer, and the pcapng file holds UDP datagrams with
       the right checksums and the events as comments (§8 item 3);
     - the diagnosis gives a UDP socket's steps and cause, and for a socket whose `RemoteHost`
       and `RemotePort` answer a sender it keeps, the `list` part `answers <address>:<port>,
       which sent a datagram` (§8 item 4);
     - the link's `Detail`, its counters with the datagrams dropped, and its endpoint in the fleet
       topology (§8 item 7, §9).
3. **On a chip:** the device-in-the-loop case runs a `TcpClient` and a `UdpSocket` of an ESP32-C6
   against the bench computer over the reviewed topology. It includes a peer that falls silent
   (the bench computer drops the chip's packets), which the block reports as `PeerSilent` within
   45 s. The chip step adds the tests of its sockets (§10 item 2).

## 13. Later steps

Each is specified before it is built:
- TLS on a `TcpClient` and a `TcpServer`;
- IPv6 addresses, networks and names;
- UDP multicast;
- limiting a server's clients by address.

The layer under the CODESYS profile that maps CODESYS's `SysSocket` calls onto these blocks, so
that CODESYS socket code compiles unchanged, was a later step too (owner, 12 December 2026). It is
specified in §14.

## 14. The SysSocket layer

**Specification 52.** Its step 3 moves SysSocket's mapping onto the blocks into the Comm library's code (RC-23).

A CODESYS program reaches the network through the `SysSocket` library: `SysSockCreate`,
`SysSockConnect`, `SysSockSend` and the calls that go with them. The SysSocket layer lets such a
program build and run unchanged under the CODESYS profile (specification 07 §2.10) on the sockets
of this specification. Each socket the program creates is one of the three blocks, and each call
works on it as §4 to §6 say. It takes **non-blocking sockets only** (item 5). The owner asked for
the layer on 12 December 2026. Where CODESYS's own help is silent, the choices below are decided
under the owner's delegation of 16 December 2026 ("do whats best and most professional"), as
PLC practice and the CODESYS help give them, for the owner to review; item 11 lists them.

Every rule of §3 to §9 holds for a socket made this way, because it is one of the blocks: `connect`
and `listen` of `[runtime.sockets]` list what it may reach (§3), a refusal and a failure have the
causes and texts of §7, its link `tcp:<path>`, `tcp_server:<path>` or `udp:<path>` keeps its
events and traffic and is diagnosed as any link is (§8, §9), and a recording keeps what the runtime
writes into it (§11). The layer has no list, no rule and no text of its own for any of them. In
particular `SysSockSendTo` sends through the `Comm.UdpSocket` of its socket, so that the runtime
checks its destination with the one rule of §3 item 1 and §6 item 3, whatever that rule is.

1. **The library.** `libraries/syssocket` is a Structured Text package, `SysSocket`, which depends
   on the Comm library (§2). A project adds it to `[dependencies]` as it adds Comm, and sets
   `[project] vendor_profile` to `codesys`, `beckhoff` or `twincat`, whose pointer rules let
   `ADR(array)` bind the `POINTER TO BYTE` that the calls take (specification 02 §4.4). It
   declares CODESYS's names with CODESYS's types, members and values, each in the namespace that
   its library has in CODESYS, `SysSocket`, `SysTypes` or `CmpErrors`, and once more without a
   namespace, since a CODESYS program writes `SysSocket.SysSockSend` or `SysSockSend` (item 11 D1):
   - the types `RTS_IEC_HANDLE`, `RTS_IEC_RESULT`, `SOCKADDRESS`, `INADDR`, `UDINT_IN_BYTES`,
     `UDINT_IN_WORDS`, `SOCK_HOSTENT` (D17), `SOCKET_FD_SET` and `SOCKET_TIMEVAL`;
   - the constants of `SysSocket Interfaces`'s list that the supported calls take or return, among
     them `SOCKET_AF_INET`, `SOCKET_STREAM`, `SOCKET_DGRAM`, `SOCKET_IPPROTO_TCP`,
     `SOCKET_IPPROTO_UDP`, `SOCKET_SOL`, the `SOCKET_SO_*` options, `SOCKET_TCP_NODELAY`,
     `SOCKET_FIONBIO`, `SOCKET_FIONREAD`, `SOCKET_MSG_*`, `SOCKET_SD_*`, `SOCKET_INADDR_*` and
     `SOCKET_FD_SETSIZE`, and `RTS_INVALID_HANDLE`;
   - the result codes as the constants of the namespace `Errors`, `Errors.ERR_OK` or
     `CmpErrors.Errors.ERR_OK` and the rest of the codes that item 6 names, as CODESYS's list
     `Errors` (`CmpErrors2 Interfaces`), which is `qualified_only`, has them (specification 04,
     "USING Directive", rule 7);
   - the functions of item 4 with CODESYS's names, parameters and result types, among them
     `__XINT` for a length (specification 02 §1), `POINTER TO RTS_IEC_RESULT` for `pResult`
     and, for the set of the `SysSockFd*` calls, an in-out `SOCKET_FD_SET` where CODESYS has
     a `REFERENCE TO` input (D15). A text that CODESYS takes as a `REFERENCE TO STRING`, a variable
     of any length, is here an input of up to 255 characters, which takes a literal too, or for
     the text that `SysSockInetNtoa` fills an in-out (docs/IEC_DEVIATIONS.md DEV-035).

   `RTS_IEC_HANDLE`, `RTS_IEC_RESULT` and `RTS_INVALID_HANDLE` are elements of `SysTypes`, the
   result codes of `CmpErrors`, and the rest of `SysSocket`. The calls that item 10 lists as
   unsupported are not declared, so that a program that uses one does not build, and the build names
   it.
2. **Where it runs, and what Rust owns.** A compiled program calls nothing in the runtime
   (specification 34 LOAD-06), so a `SysSock*` function is no function of the runtime: it is a
   function of the library, in Structured Text, which runs inside the scan like any program
   function and works on a table of sockets that the library owns (item 3). It never waits and
   never touches the network. It reads what the runtime wrote into the socket's block before the
   scan, copies bytes between the program's buffer and the socket's, sets the block's inputs and
   calls it, as a program calls a block (§4 item 2). The runtime then does the work between the
   scans, with the rules of §4 to §6. So the rules split in two:
   - **The runtime, in Rust, owns every rule that depends on the network:** what a block's state
     and latest error mean as a CODESYS result. With each write of a block of the layer (item 3),
     it writes two outputs that the blocks of the Comm library have not: `SockResult`, the result
     code that the block's state and latest error give (item 6), and `SockWrites`, how many times
     the runtime has written the block, which lets a call tell a new write from the last one. The
     mapping is a function of the portable core (`trust-runtime-core`, `sockets::codesys`), the
     same on every runtime (§10 item 3), and the core's tests prove it. A recording keeps the
     layer's outputs as it keeps the others (§11).
   - **A block of the layer sends, receives and closes as a CODESYS program expects of a socket**,
     whose buffers are the operating system's there. The runtime knows such a block by its output
     `SockResult`; in any other block a member with a name of the layer's is the program's own. It
     treats a block of the layer in four ways that it does not treat the Comm library's own blocks:
     - *Sends follow one another.* The requests of one scan are one request, of the last one's
       `TxLength`, and the runtime takes it while earlier ones are still on their way, which go to
       the network in their order (§4 item 4 refuses it with `SendBusy`). `Busy` is TRUE while 64
       requests are on their way.
     - *A failed send shows once.* A send that fails while the connection or the socket stays open
       shows `Error` and its cause at the next write, the last one of several, and at no later write.
     - *No room, no bytes.* While the block's input `SockHold` is TRUE, a write brings the outputs but
       no bytes and no datagram: they wait in the runtime, as when no program calls the block (§4
       item 3, §6 item 2).
     - *A close waits for the sends.* When `Enable` becomes FALSE, the runtime takes the request that
       the same scan made, and closes the connection or the socket at the first scan that finds every
       request gone to the network, or at the first one 5 s after, when the rest end as `Aborted`
       (§4 item 1). Until then the block shows the state that it had, and then `State` as
       `Disabled`.
   - **A server block of the layer serves one client only**: when its client's connection ends the
     port does not give it the next client, and it is free for one only once it has been switched
     off and on again (§5 item 2, item 8). From its client on the block is that client's socket and
     shows nothing further of its port, so that a port that can no longer listen does not hide how
     the client's connection ended. The rule is the port's, in the portable core
     (`sockets::server`), so that a socket of the program never takes the connection of the one
     before it, whatever the layer has done since.
   - **The runtime numbers the connections.** Every connection and every UDP socket of the program's
     blocks takes the next number, from 1, as it opens. A client or server block of the layer shows
     that of its connection in a third output, `SockConnection`: 0 before it has one, and the same
     number after the connection has ended, until the block is switched off. So the layer knows that a
     connection was there, also one that opened and ended between two writes, and which of two clients
     came first (item 8).
   - **Structured Text owns only what the call's own arguments decide, which no step between the
     scans can answer in time:** the checks of a call's address family, type, protocol, size,
     pointers and flags, the copying of bytes, the gathering of one scan's sends, the bookkeeping of
     which handle is in which state and which address stands for which name (item 4), and the
     reading of the layer's outputs. It adds no cause, no text of a network failure and no address
     rule.
3. **Handles and the table.** `RTS_IEC_HANDLE` is `POINTER TO BYTE`, as CODESYS declares it. The
   library owns 16 slots, one socket each, in global lists that keep their values between the
   scans (§2 item 5), and a handle points at one byte of its slot, so that no handle of another
   variable, and none of a closed socket, names a socket. `RTS_INVALID_HANDLE` is the `NULL`
   pointer: CODESYS gives it the value -1, which a pointer of truST's cannot hold, and a program
   compares the name. A call with any other handle answers `ERR_SOCK_NOTSOCKET`.
   - A slot holds a `Comm.TcpClient`, a `Comm.TcpServer` and a `Comm.UdpSocket`, derived each
     with the outputs of item 2, of which at most one is enabled, and a send buffer, a
     receive buffer and a hold of what the program has not taken: a stream's received bytes, or a
     datagram socket's datagrams with their lengths and senders (item 7). Its blocks are
     `SysSocket.Tcp[n]`, `SysSocket.Srv[n]` and `SysSocket.Udp[n]`, so that
     their links are `tcp:SysSocket.Tcp[3]`, `tcp_server:SysSocket.Srv[3]` and
     `udp:SysSocket.Udp[3]` (§9).
   - **Limits:** 16 slots; 4,096 bytes sent a scan on a stream socket, in as many calls as the
     program makes; one datagram sent a scan on a datagram socket, of at most 4,096 bytes; 4,096
     bytes received a write, and 8,192 held; a datagram socket holds up to 8 datagrams that the
     program has not taken, within those 8,192 bytes (item 7); the addresses of 16 names (item 4). A
     listening socket takes up to 4 slots to wait for clients (item 8), and an accepted client one.
     A larger send is accepted in part (item 7), and a larger datagram is refused
     (`ERR_SOCK_MSGSIZE`) or, when received, cut (§6 item 2). A chip with less memory for the
     library's lists than 16 slots take needs a library of smaller lists, which a chip's project
     makes by changing the constants `SlotCount`, `BatchSize`, `HoldSize`, `QueueDepth` and
     `NameCount` at the top of `syssocket/src/slots.st`.
   - **A slot that a function cannot take.** A function of the library that meets a slot of a kind
     it has no rule for, such as a function that works on a block meeting a free slot, has found
     the layer's own state wrong, not the program's: a call of the program works on a slot that is
     open, and the layer's own loops take the kinds they need, so no call brings one. The function
     does nothing else, and the program sees the error as it sees a refusal (item 5): the slot's
     `LastError` says `internal error: <function> met a slot of a kind it does not take`, with
     the function's name, and `Refusals` counts it. A listener is no such slot for any function:
     it has no block of its own, so a function that works on a block has nothing to do for it, and
     it is never ready for a send.
   - **The forms in which CODESYS code writes the calls** build as they are:
     - a handle compared with `RTS_INVALID_HANDLE`, or declared with it,
       `handle : SysTypes.RTS_IEC_HANDLE := SysTypes.RTS_INVALID_HANDLE`;
     - a `CASE` on a result with the codes as its labels, `Errors.ERR_OK:` (specification 06 §6
       rule 2);
     - `sin_port := SysSockHtons(port)`, a `WORD` stored in a `UINT` (specification 44 0.74);
     - `SysSockInetAddr(ip, ADR(addr.sin_addr.ulAddr))`, which writes the number into the socket
       address itself, a member of a `STRUCT OVERLAP` (specification 02 §3.6);
     - `SysSockSend(h, ADR(telegram), SIZEOF(telegram), 0, ADR(result))` of a structure
       (specification 02 §4.4);
     - `p := host.pAddrList[0]` with a `POINTER TO DWORD` or a `POINTER TO UDINT`, whose `p^` is the
       address (specification 02 §4.4).
4. **The calls.** What a call does, as a socket of the table, and what it answers (item 6 gives the
   codes, item 7 what a call answers while the block has nothing yet):
   - `SysSockCreate(af, type, protocol, pResult)` takes a free slot for a stream socket
     (`SOCKET_STREAM` with protocol 0 or `SOCKET_IPPROTO_TCP`) or a datagram socket
     (`SOCKET_DGRAM` with 0 or `SOCKET_IPPROTO_UDP`), blocking (item 5), and answers its handle.
     It answers `RTS_INVALID_HANDLE` with `ERR_SOCK_AFUNSUPPORTED` for another family than
     `SOCKET_AF_INET`, `ERR_SOCK_PROTOUNSUPPORTED` for another type or protocol, and
     `ERR_SOCK_NOBUFFER` when every slot is taken. `pResult` may be `NULL`.
   - `SysSockIoctl`: `SOCKET_FIONBIO` with a value other than 0 makes the socket non-blocking, 0
     makes it blocking; `SOCKET_FIONREAD` gives the bytes a `SysSockRecv` could take now, or the
     length of the datagram a `SysSockRecvFrom` could take. Another command answers
     `ERR_NOT_SUPPORTED`.
   - `SysSockSetOption` takes `SOCKET_SO_KEEPALIVE`, which sets the block's `KeepAlive` to `T#30s`
     for a value other than 0 and to `T#0s` for 0 (§8 item 6), and answers `ERR_OK` without effect
     for the options that the blocks have always, or that no block needs: `SOCKET_SO_REUSEADDR`,
     `SOCKET_SO_REUSEPORT`, `SOCKET_SO_BROADCAST`, `SOCKET_SO_LINGER`, `SOCKET_SO_SNDBUF`,
     `SOCKET_SO_RCVBUF`, `SOCKET_SO_SNDTIMEO`, `SOCKET_SO_RCVTIMEO` and `SOCKET_TCP_NODELAY`
     (a block sends at once, §4 item 4, and never waits). Another option answers
     `ERR_NOT_SUPPORTED`. `SysSockGetOption` gives `SOCKET_SO_ERROR`, the failure that no call
     has reported yet (0 for none), and `SOCKET_SO_TYPE`; another option answers
     `ERR_NOT_SUPPORTED`.
   - `SysSockBind`: for a datagram socket it enables the `Comm.UdpSocket` on the address and port
     (`LocalHost` empty for `SOCKET_INADDR_ANY`, `LocalPort`), so that it opens between the scans
     (§6 item 1); for a stream socket it remembers them for `SysSockListen`. It answers `ERR_OK`;
     a refusal of the open (`NotAllowed`, `PortInUse`, `PortDenied`, §7) shows at the next call
     that reads or sends (D4). A second bind answers `ERR_PARAMETER`.
     - A stream socket that connects or is connected cannot be bound, for the whole time that
       `SysSockListen` below refuses it (after its connect failed or its connection ended too,
       until the program closes it); an operating system's `bind()` refuses a socket that connects
       or is connected with `EINVAL`. The call answers `ERR_PARAMETER`, as a second bind does, and
       changes nothing: its connect or its connection goes on, and a later `SysSockConnect`
       answers as it would have without the bind. A bind that the call took would make each later
       `SysSockConnect` answer `ERR_NOT_SUPPORTED` while the connection works.
   - `SysSockConnect` enables the `Comm.TcpClient` on `Host` (the address, as dotted text) and
     `Port`. It answers by item 7.
   - `SysSockListen(h, backlog)` turns a bound stream socket into a listener and takes up to
     `backlog` slots, at most 4, as servers on the address and port (item 8). It answers `ERR_OK`;
     a `backlog` below 1 or a socket not bound answers `ERR_PARAMETER`.
     - A socket that connects or is connected cannot listen, as an operating system's `listen()`
       refuses a connected socket: the call answers `ERR_SOCK_ISCONNECTED` (16#20D). It holds for
       a client that `SysSockConnect` has started (while it connects, once it is connected, and
       after its connect failed or its connection ended, until the program closes it) and for a
       client that `SysSockAccept` took. The refusal comes before the checks of the address and
       the backlog, so a connecting socket that was never bound answers it too.
     - The call changes nothing: the socket stays the stream socket it was, no slot is taken, and
       its connect or its connection goes on, so that the calls after it answer as they would have
       without it.
   - `SysSockAccept` answers by item 8.
   - `SysSockSend` and `SysSockRecv` work on a stream socket, `SysSockSendTo` and `SysSockRecvFrom`
     on a datagram socket; the other pair answers `ERR_NOT_SUPPORTED`. Each takes `diFlags` of
     `SOCKET_MSG_NONE` or `SOCKET_MSG_DONTWAIT` (which makes the one call non-blocking, item 5);
     another flag answers `ERR_NOT_SUPPORTED`. A length below 1 or a `NULL` buffer answers `0`
     with `ERR_PARAMETER`. Item 7 gives the rest.
   - `SysSockSelect` answers by item 9.
   - `SysSockClose` disables the socket's block, so that the runtime closes the connection or the
     socket (§4 item 1, §6 item 1), and answers `ERR_OK`. The bytes and the datagrams that the
     program sent before go to the network first, those of the same scan too (item 2, D18). The slot
     is free again once its block shows that it is disabled: in the scan after, or at once for a
     socket that the runtime has not been asked to open before this scan. When bytes were
     still on their way at the close, the next call that needs a slot, such as `SysSockCreate`, asks
     the closed slot's block how far it is, and the slot is free for a call of the scan after that.
     On a listener it closes the slots that wait for clients, and the clients not yet accepted, too.
     `SysSockShutdown` with `SOCKET_SD_BOTH` answers `ERR_OK` and does nothing; the close that
     follows ends the socket. One direction only answers `ERR_NOT_SUPPORTED`, since no block
     half-closes.
   - `SysSockGetHostByName(szHostName, pHost)` fills the `SOCK_HOSTENT` at `pHost` and answers
     `ERR_OK` at once (D16, D17). An address of four numbers gives itself. A name gives an address
     that stands for it, one of 240.0.0.0/8, which no network uses; while the layer keeps the name,
     it gives the same one, and no other name does. The addresses go round: one whose name the layer
     no longer keeps is given to another name after more than 16 million others. `SysSockConnect`
     and `SysSockSendTo` to that address give the block's `Host` or `RemoteHost` the name, so that
     `connect` of `[runtime.sockets]` decides on the name, and the runtime resolves it for each
     connection anew (§3 item 2); `SysSockGetPeerName` answers the address that the program
     connected to. A name that does not resolve shows where a failed connect or send shows, as
     `ERR_SOCK_HOSTNOTFOUND`; after such a connect the next lookup of the name, while the layer
     keeps it, answers it too, once, for a program that looks the name up again and expects the
     failure there, as on CODESYS. The layer keeps the 16 names looked up last: a connect or a send
     to the address of a name that it no longer keeps, or to one of 240.0.0.0/8 that it never gave,
     answers `ERR_SOCK_HOSTNOTFOUND`. So does a lookup of an empty name; a name longer than the 80
     characters of a `Host` (§4) and a `NULL` `pHost` answer `ERR_PARAMETER`.
   - `SysSockGetPeerName` gives the address and port of a connected stream socket's peer, and
     `SysSockGetSockName` the local address and port that a socket was bound to; the local port
     of a connection that no bind named is chosen by the network and not known to the program (a
     block does not give it), and answers `ERR_NOT_SUPPORTED`.
   - `SysSockInetAddr`, `SysSockInetNtoa`, `SysSockHtons`, `SysSockNtohs`, `SysSockHtonl`,
     `SysSockNtohl`, `SysSockFdZero`, `SysSockFdInit` and `SysSockFdIsset` work on the program's
     values only, as CODESYS's do. The byte order is the target's, little-endian on every target
     of truST, so the conversions swap the bytes; an address given as text that is no dotted
     decimal address of four numbers from 0 to 255 answers `ERR_PARAMETER`.
5. **Blocking sockets are refused.** A socket is blocking until `SysSockIoctl` sets it
   non-blocking, as in CODESYS. A call that would wait for the network on a blocking socket
   (`SysSockConnect`, `SysSockAccept`, `SysSockSend`, `SysSockRecv`, `SysSockSendTo` and
   `SysSockRecvFrom`, unless `SOCKET_MSG_DONTWAIT` makes it non-blocking) does nothing else: it
   answers `ERR_NOT_SUPPORTED`, and `0` or `RTS_INVALID_HANDLE` where it answers a count or a
   handle. A blocking call waits inside the scan, which cannot keep its meaning when the runtime
   does the network's work between the scans (§10 item 1); a program that waits in a loop of one
   scan for a byte would never receive it, and the watchdog would end the scan (specification 11).
   The refusal can be seen:
   - the answer is a code a program tests, and no operation is done on the network;
   - the socket's `SysSocket.Info[n].LastError` (item 3) says why, in the words of §7, at most 120
     characters: `<call> refused: the socket is blocking; make it non-blocking with SysSockIoctl and
     SOCKET_FIONBIO`, and `SysSocket.Info[n].Refusals` counts them; both stay readable after the
     program closes the socket, until a new socket takes its slot;
   - the calls that wait for nothing (`SysSockBind`, `SysSockListen`, `SysSockIoctl`,
     `SysSockSetOption`, `SysSockClose` and the others) work on a blocking socket, since one of
     them makes it non-blocking; a socket that `SysSockAccept` returns is as non-blocking as its
     listener (D9).
   - `SysSockSelect` does not wait either: a finite timeout is taken as 0 (item 9), and a timeout
     that waits without end (`NULL`, or a negative `tv_sec` or `tv_usec`) is refused as a
     blocking call is: it answers `ERR_NOT_SUPPORTED`, and the `LastError` of the first socket
     in the sets says `SysSockSelect refused: it would wait for the network; give a timeout of
     0 and call it once a scan`.

   What to check, for the program's author: that it calls `SysSockIoctl(h, SOCKET_FIONBIO,
   ADR(one))` with `one <> 0` after `SysSockCreate`, and that it calls each socket call once a scan
   and acts on `ERR_SOCK_WOULDBLOCK`.
6. **Results.** A call answers an `RTS_IEC_RESULT` of CmpErrors2's `Errors`, in `pResult` or as its
   own value. The runtime writes `SockResult`, with the outputs of each write, for the block's
   state and latest error: the code of the error when `Error` is TRUE, and otherwise `ERR_OK`
   for a block that is `Connected`, `ERR_SOCK_WOULDBLOCK` for one that resolves, connects, listens
   without a client or opens, and `ERR_SOCK_NOTCONNECTED` for one that is `Disabled`. The codes of
   the causes of §7 are:

   | `ErrorID` (§7) | Code | Value |
   |---|---|---|
   | `None` | `ERR_OK` | 16#0 |
   | `NotAllowed` | `ERR_SECURITY_CHECKS_FAILED` | 16#39 |
   | `CannotResolve` | `ERR_SOCK_HOSTNOTFOUND` | 16#20B |
   | `Refused` | `ERR_SOCK_CONNREFUSED` | 16#209 |
   | `NoAnswer` | `ERR_SOCK_TIMEDOUT` | 16#20A |
   | `Unreachable` | `ERR_SOCK_HOSTUNREACHABLE` | 16#20C |
   | `ClosedByPeer` | `ERR_SOCK_CLOSED` | 16#211 |
   | `ConnectionLost` | `ERR_SOCK_CLOSED` | 16#211 |
   | `PeerSilent` | `ERR_SOCK_TIMEDOUT` | 16#20A |
   | `PortInUse` | `ERR_SOCK_ADDRINUSE` | 16#207 |
   | `PortDenied` | `ERR_SECURITY_CHECKS_FAILED` | 16#39 |
   | `SendBusy` | `ERR_SOCK_WOULDBLOCK` | 16#206 |
   | `NotConnected` | `ERR_SOCK_NOTCONNECTED` | 16#20E |
   | `TxLengthTooLarge` | `ERR_SOCK_NOBUFFER` | 16#205 |
   | `DatagramTooLarge` | `ERR_SOCK_MSGSIZE` | 16#210 |
   | `Aborted` | `ERR_SOCK_CLOSED` | 16#211 |
   | `NoBuffer` | `ERR_SOCK_NOBUFFER` | 16#205 |
   | `NoFreeSocket` | `ERR_SOCK_NOBUFFER` | 16#205 |
   | `NoNetwork` | `ERR_SOCK_NOTINITIALIZED` | 16#201 |
   | `Other` | `ERR_FAILED` | 16#1 |

   The calls themselves add `ERR_PARAMETER` (16#2) for an argument they refuse,
   `ERR_SOCK_NOTSOCKET` (16#202) for a handle that is none, `ERR_SOCK_AFUNSUPPORTED` (16#203),
   `ERR_SOCK_PROTOUNSUPPORTED` (16#204), `ERR_SOCK_ISCONNECTED` (16#20D, items 4 and 7),
   `ERR_NOT_SUPPORTED` (16#18) for a mode, option or form that the layer does not take, and
   `ERR_OK`. The codes carry CODESYS's values (`CmpErrors2 Interfaces`).
7. **What a call answers while the block has nothing yet.** A call that a socket cannot answer yet
   answers `ERR_SOCK_WOULDBLOCK`, as CODESYS does on a non-blocking socket ("the call would
   otherwise wait"), and never waits. A program polls: it calls once a scan, and the runtime's
   write of the scan after (§4 item 2) brings the answer. The calls read the writes as follows.
   - **`SysSockConnect`.** The first call on a stream socket enables the block and answers
     `ERR_SOCK_WOULDBLOCK`. Each later call with the same address and port answers by the block's
     write: `ERR_SOCK_WOULDBLOCK` while it connects, `ERR_OK` once it is connected, on each call,
     and the code of the failure when it failed (item 6), which the call repeats until the
     program closes the socket. A connection that opened and ended before a write showed it did
     not fail: the call answers `ERR_OK` while a `SysSockRecv` may still find bytes of a connection
     that has ended, as an operating system does, and the code of its end after that. The block
     connects once: the layer sets `RetryTime` to a hundred years (`T#36500d`) and disables the block
     when it fails, so that the runtime neither tries a failed connect again nor makes a connection
     that has ended anew behind the program's back, however long its last bytes wait to be read. It
     gives `Timeout` as `T#30s`. A call with another address or port
     answers `ERR_SOCK_ISCONNECTED`, and changes nothing. A stream socket that was bound to a
     local port other than 0 answers `ERR_NOT_SUPPORTED`: a `Comm.TcpClient` connects from a port
     that the network chooses. The address is the numbers of `sin_addr`, written as the dotted
     text that `Host` takes (§4), or the name that an address of `SysSockGetHostByName` stands for
     (item 4); the port is `sin_port` converted from network order.
   - **`SysSockSend`.** A socket that is not connected answers `0` with `ERR_SOCK_NOTCONNECTED`
     while it is fresh or connecting, and with the code of its end after that. A failure of an
     earlier send, which the block shows with `Error` while it stays connected, is answered once,
     by the next call that sends or receives, and then cleared (D6). Otherwise the call copies as
     many of its bytes as there is room for into the send buffer, behind those of the scan's
     earlier sends, 4,096 in all, and answers their number as accepted and `ERR_OK`. The runtime
     takes what the scan's sends gathered as one request, and hands it to the network behind those
     of the scans before (item 2). So a program sends in every scan, and several times in one. A
     call answers `0` with `ERR_SOCK_WOULDBLOCK` when it finds no room: the scan's sends have filled
     the buffer, or the network has not taken the last 64 requests (`Busy`). The program sends the
     rest of a larger buffer in later calls. Received bytes that it has not read keep no send back.
   - **`SysSockRecv`.** Each write of the block's bytes into `RxBuffer` (§4 item 3) is moved on
     the next call into the hold, and the call copies `min(diBufferSize, held)` bytes out of it,
     in order, answers that number and `ERR_OK`. A call that finds none answers `0` with
     `ERR_SOCK_WOULDBLOCK` while the socket is connected, `ERR_SOCK_NOTCONNECTED` while it is
     fresh or connecting, and, once the connection has ended and the runtime has written a
     block with no bytes left (§4 item 3), with the code of its end: `ERR_SOCK_CLOSED` for a peer
     that closed it, or a code of item 6; until that write it answers `ERR_SOCK_WOULDBLOCK`, since
     bytes may still come. No byte is lost or reordered, and bytes that arrived
     before the end are answered first. While more than 4,096 bytes are held, `SockHold` is TRUE, so
     that the runtime keeps those that arrive (item 2), and TCP slows a peer that sends faster than
     the program reads (§4 item 3).
   - **`SysSockSendTo`.** A datagram socket opens at the first bind or, if none was made, at its
     first call that sends or receives, on a port that the network chooses (§6 item 1). While the
     socket is not open the call answers `0` with `ERR_SOCK_WOULDBLOCK`, since a block that is
     not open refuses a send (`NotConnected`, §4 item 4), and the program calls again in a
     later scan (D7). When it is open the call checks the length (`ERR_SOCK_MSGSIZE` above 4,096
     bytes, `ERR_PARAMETER` for 0 bytes, as CODESYS says), sets `RemoteHost` and `RemotePort` from
     `pSockAddr`, whose address may stand for a name (item 4), copies the bytes, calls the block
     with a rising edge of `Send` and answers the length. A request carries one datagram: a second
     call in the same scan answers `0` with `ERR_SOCK_WOULDBLOCK`, and so does one while 64 requests
     are on their way. **The runtime then takes the request and checks the destination as it does for
     every `Comm.UdpSocket`** (§6 item 3): `connect` of `[runtime.sockets]` must allow
     it, a broadcast address needs an address entry, and a refused send ends with `Error` and its
     cause at the next write. The call that follows reports it, as a failure of an earlier send
     is reported (above), with the code of item 6: `ERR_SECURITY_CHECKS_FAILED` for
     `NotAllowed`. The layer checks no address itself.
   - **`SysSockRecvFrom`.** It takes the oldest datagram that arrived and the program has not
     taken (below). It copies `min(diBufferSize, length)` bytes, the rest of a longer datagram
     being dropped as CODESYS's does on a datagram socket, fills `pSockAddr` with the sender
     (`sin_family`, and `sin_port` and `sin_addr` in network order) and answers the number and
     `ERR_OK`; the size that CODESYS gives by value, `diSockAddrSize`, is not read. A datagram of 0
     bytes answers `0` with `ERR_OK` and the sender. Without a datagram it answers `0` with
     `ERR_SOCK_WOULDBLOCK`, or `ERR_SOCK_NOTCONNECTED` for a socket not open after a failed open,
     with the code of the failure.
   - **A datagram waits until `SysSockRecvFrom` takes it** (D8), oldest first, whatever else the
     program calls. Each write of a datagram (§6 item 2) is kept by the next call of the library
     that works on the socket, with its bytes, its length and its sender together, so that a
     `SysSockSelect` or `SysSockIoctl` that polls the socket, a `SysSockSendTo`, or the arrival of
     the next datagram never loses or alters it. The layer keeps up to 8 datagrams, within 8,192
     bytes, for a socket. While it has no room for one more of any size (8 kept, or more than 4,096
     bytes), `SockHold` is TRUE, so that the runtime keeps the datagrams that arrive (item 2, §6 item
     2), whatever the program calls: one that polls less often than datagrams come, or that only
     sends, loses none before the runtime's own limits of §6 item 2.
   - **Reading what a write shows.** A call reads a block's outputs once the runtime has written
     them, so an answer is as new as the last write: a call in the scan that sets the block's
     inputs reads what the scan before it left, as §4 item 1 says.
8. **A server.** A socket that `SysSockBind` named and `SysSockListen` turned into a listener holds
   no connection itself. The layer takes up to `min(backlog, 4)` free slots as pending, enables
   their `Comm.TcpServer` on the listener's `LocalHost` and `Port` (§5 item 1: `listen` of
   `[runtime.sockets]` must allow them, and one listener of the runtime serves them all, each new
   client going to the first pending slot, the others turned away, §5 item 1), and takes
   another when one is taken or none is free yet.
   - `SysSockAccept` on a listener answers the handle of the pending slot whose client has the
     lowest number (`SockConnection`, item 2), one that has left again included. So a program accepts
     its clients in the order in which they connected, as an operating system's `accept()` gives
     them, whichever slots they have. The call fills `pSockAddr` with the client (`ClientHost` and
     `ClientPort`) and `pdiSockAddrSize`, answers `ERR_OK`, and makes the slot a socket of the
     program, which is as non-blocking as its listener. It then takes a free slot to wait in its
     place. A client that connected, sent and left between two writes of the block is accepted as
     one that is there: its bytes are held (item 7), and a read answers `ERR_SOCK_CLOSED` after
     them. Its address is the last one that a write of the block showed, and 0.0.0.0 with port 0
     when none did, since a block shows no client once it has left (§5 item 2).
   - Without a client it answers `RTS_INVALID_HANDLE` with `ERR_SOCK_WOULDBLOCK`; when a pending
     server failed to listen it answers with the code of that failure (`NotAllowed`, `PortInUse`,
     `PortDenied`, item 6); when no slot is pending and none is free, `ERR_SOCK_NOBUFFER`.
   - A client that connects while no slot is pending is turned away at once, as §5 item 1 says
     for a port whose blocks are taken; the link of the first server on the port records it.
   - A socket that `SysSockAccept` returned is a stream socket in all else. The handle is that
     connection's alone: a block of the layer serves one client only (§5 item 2), so that when
     its client's connection ends the port does not give the block the next client, though the
     layer has not switched the block off yet. The next client goes to another pending slot, and
     the layer switches the block off when it next works on the slot (item 4), whether the
     program closed the socket or found the connection ended.
   - A slot that waits for a client is no handle of the program; `SysSockClose` of the listener
     frees it, and ends a client that connected to it and was not accepted.
9. **Select.** `SysSockSelect` takes the sets of handles that the program filled with the
   `SysSockFd*` calls and answers at once, leaving only the ready handles in each set:
   - a handle is ready for reading when a read would not answer `ERR_SOCK_WOULDBLOCK`: a stream
     socket with bytes held, a datagram socket with a datagram, a listener with a client waiting
     (one that connected, sent and left before the program accepted it is waiting, as
     `SysSockAccept` takes it, item 8), and a socket whose connection ended and whose bytes have
     all been taken (a read answers its end);
   - for writing when a send would not answer `ERR_SOCK_WOULDBLOCK`: a connected stream socket and an
     open datagram socket that have room for one (item 7), a socket whose connect ended, whether it
     connected or failed (a program finds out which with `SysSockGetOption` and
     `SOCKET_SO_ERROR`), and a socket whose connection ended (a send answers its end);
   - for an exceptional condition when the connection failed.
   - It answers `ERR_OK` and `pdiReady`, the number of ready handles over the three sets, when any
     is ready, and otherwise `ERR_SOCK_TIMEDOUT` and 0. It never waits: a timeout of any length is
     0 (D10), and one that waits without end is refused (item 5).
10. **Calls the layer does not take, and why.** They are not declared (item 1), so that a program
    that uses one does not build, and the build names the call.
    - `SysSockRecvMsg`: a message structure for ancillary data, which no block has;
      `SysSockRecvFrom` gives the datagram and its sender.
    - `SysSockCreateUdp`, `SysSockCloseUdp`, `SysSockSendToUdp`, `SysSockRecvFromUdp`,
      `SysSockRecvFromUdp2` and `SysSockGetRecvSizeUdp`: a second interface for UDP, with a
      handle of its own, which waits for the network inside its calls. `SysSockCreate` with
      `SOCKET_DGRAM` gives the same socket.
    - `SysSockGetHostName`: the computer's own name, which the operating system and the deployment
      own, and no block gives.
    - `SysSockPing`: no block sends ICMP.
    - `SysSockGetFirstAdapterInfo`, `SysSockGetNextAdapterInfo`, `SysSockGetSubnetMask`,
      `SysSockSetIPAddress`, `SysSockSetIpAddressAndNetMask`, `SysSockSetSubnetMask` and
      `SysSockSetDefaultGateway`: they read and change the computer's own network settings,
      which the operating system and the deployment own, not a program.
    - `SysSockGetOSHandle`: the operating system's descriptor, which the runtime keeps.
    - Forms of the supported calls that answer `ERR_NOT_SUPPORTED`: raw, sequenced and reliable
      datagram sockets; `connect`, `send` and `recv` on a datagram socket (a block takes the
      destination of each send and every sender); `SOCKET_MSG_OOB`, `SOCKET_MSG_PEEK` and the other
      flags; a stream socket's local port before `connect`; the options of multicast and the
      other options that item 4 does not name; and one direction of `SysSockShutdown`.
11. **Decisions.** Each is a choice for the owner to review, with what CODESYS's help says and
    why. The CODESYS help is the source unless a decision says otherwise.
    - **D1 Names.** CODESYS gives each library a namespace, and a program may write it before the
      name of an element or leave it out ("Operator: Library Namespace"). So the library declares
      each element in its namespace, and `short_names.st` gives each its name alone: a type as a data
      type of that type, a constant with that value, and a call that calls it. The namespaces of
      the two libraries behind `SysSocket`, `SysSocket_Implementation` and `SysSocket_Interfaces`,
      are not declared; a program that writes one writes `SysSocket` instead.
    - **D2 Handles.** `RTS_IEC_HANDLE` is the pointer CODESYS declares, so that a variable of that
      type and a comparison with `RTS_INVALID_HANDLE` build unchanged. A variable of type `UDINT`
      that takes a handle, as CODESYS V2 programs had, is a type error.
    - **D3 Connect.** CODESYS's help says nothing of a non-blocking `SysSockConnect`'s answers. The
      layer answers as a non-blocking connect of the operating systems does: not yet,
      `ERR_SOCK_WOULDBLOCK`; done, `ERR_OK`, which a program that tests only for success finds
      on its call; another address, `ERR_SOCK_ISCONNECTED`.
    - **D4 Where a failure shows.** A bind, a listen and the first send are answered `ERR_OK` or as
      accepted, and a failure that the runtime finds between the scans, such as `NotAllowed` or
      `PortInUse`, shows at the next call that reads or sends on the socket, as a failure of the
      network does on any non-blocking socket; the block's link and its events show it at once
      (§8).
    - **D5 Sends.** CODESYS's calls hand their bytes to the operating system, whose send buffer takes
      those of many calls. So programs send several times in a scan and in every scan, and many
      treat an answer of 0 bytes as a failure and close. The layer does as they expect, within
      limits that a program can meet: 4,096 bytes a scan, and 64 requests that the network has not
      taken. Past them it answers `ERR_SOCK_WOULDBLOCK`, as a non-blocking socket does whose send
      buffer is full. A program that sends and never reads goes on sending, as with an operating
      system's socket, while its peer's bytes wait and TCP slows the peer. Datagrams go one a scan,
      where an operating system takes many.
    - **D6 A failure of a send.** A send that failed after it was accepted is reported once, by
      the next call that sends or receives, and cleared, as the operating systems report a
      socket's pending error (`SOCKET_SO_ERROR`).
    - **D7 A datagram socket that is not open.** `SysSockBind` answers at once, and the socket
      opens between the scans, so a `SysSockSendTo` in the same scan answers `ERR_SOCK_WOULDBLOCK`.
      The program calls again in a later scan. CODESYS opens in the call.
    - **D8 A datagram not taken.** A datagram waits for `SysSockRecvFrom`, oldest first, and a
      call that does not take it never loses it (item 7). CODESYS runs on the operating system's
      socket, which keeps the datagrams that arrived until the program reads them, whatever it
      calls between, and drops the newest only when its receive buffer is full; the layer does the
      same with a queue of its own, of 8 datagrams and 8,192 bytes, behind which the runtime keeps
      the rest (item 2), since a block shows one datagram a write (§6 item 2) and a program that
      polls with `SysSockSelect` or sends between its reads would otherwise lose the datagram it
      meant to read.
    - **D9 Accepted sockets.** They are non-blocking as their listener is (the operating systems
      differ: Linux does not pass the flag on, BSD does), so that a program that makes only the
      listener non-blocking is not refused at each call. At most 4 clients wait, whatever
      `backlog` says.
    - **D10 Select.** It never waits, so that a scan never does; a finite timeout is taken as 0. A
      program that waits on `SysSockSelect` to pace its loop is paced by its scan instead.
    - **D11 Codes without a CODESYS counterpart.** CODESYS's list has no code for a refusal by
      `[runtime.sockets]`; `ERR_SECURITY_CHECKS_FAILED`, which it describes as a generic failure of
      a security check, is the nearest, and `PortDenied`, a refusal of the operating system's
      rights, takes it too. A connection that was reset, aborted, or whose peer went silent, is
      `ERR_SOCK_CLOSED` or `ERR_SOCK_TIMEDOUT` as the nearest, and a cause the layer cannot place,
      `ERR_FAILED`.
    - **D12 Options.** Those in item 4 are accepted because no block needs them (a block sends at
      once and never waits); `SOCKET_SO_KEEPALIVE` is off, as an operating system's default is,
      until the program turns it on.
    - **D13 Length 0.** A send or receive of 0 bytes answers `ERR_PARAMETER`, as CODESYS's help
      says of `SysSockSendTo`; the operating systems' own answer differs.
    - **D14 Connect timeout and retry.** An attempt takes at most `T#30s` and the block tries once
      (item 7); an operating system's own timeout is longer, and a program that wants another
      time closes the socket itself.
    - **D15 The sets of the `SysSockFd*` calls.** CODESYS declares the set of `SysSockFdZero`,
      `SysSockFdInit` and `SysSockFdIsset` as an input, `REFERENCE TO SOCKET_FD_SET`, and the
      first two fill it. A function of truST does not write a field through an input, a
      reference among them (specification 02 §4.4), so the library declares the set
      `VAR_IN_OUT`. A call written as CODESYS code writes it, `SysSockFdZero(fds)` and
      `SysSockFdInit(h, fds)`, binds the same variable. A call that gives an expression where
      CODESYS would take a temporary does not build.
    - **D16 An address that stands for a name.** CODESYS's `SysSockGetHostByName` waits inside the
      call until a name server has answered, which no call of the layer does (item 5), and gives a
      number. A host-name entry of `connect` allows the name, not a number that it resolves to (§3
      item 1), so the runtime has to be given the name. The call therefore answers at once with a
      number that stands for the name, and the runtime decides on the name and resolves it when the
      program connects or sends, as it does for a block's `Host` (§3 item 2). The numbers are of
      240.0.0.0/4, which RFC 1112 reserves, so that none is a computer's. Two things differ from
      CODESYS: a program that shows the number, or compares it with the sender of a datagram, sees
      the one that stands for the name; and a name that no name server knows shows at the connect or
      the send.
    - **D17 `SOCK_HOSTENT`.** It has CODESYS's members. `pAddrList` points at a list of pointers to the
      addresses that a `NULL` ends, and `pAliasList` at an empty one; a name has one address here.
      `pAddrList` is a `POINTER TO POINTER TO UDINT`. CODESYS declares it `POINTER TO POINTER TO
      STRING`, after C's `char **`, though each address is four bytes and no text, and its programs
      read them through a pointer to a number, `p := host.pAddrList[0]`. `szHostname` refers to the
      name as the layer keeps it, a `STRING[80]`. What the members point at is the layer's, as it is
      the operating system's in CODESYS, and stays until the layer no longer keeps the name (item 4).
    - **D18 A close behind a send.** An operating system sends the bytes that it took from a program
      before it ends a connection that the program closes, and CODESYS programs send their last
      message and close in one scan. The layer keeps that (item 2), for at most the 5 s that the
      runtime gives a closing connection anyway (§4 item 1); the slot stays taken meanwhile.
12. **The guide, the example and the tests.**
    - `docs/guides/COMM_LIBRARY_GUIDE.md` has a chapter on the layer: how a project adds it, the
      CODESYS code of a TCP client, a host reached by its name, a TCP server and a UDP socket that
      builds unchanged, each with the answers of its run, the answers that a program tests (item 6)
      and the limits and the calls left out (items 3 and 10). A test builds and runs each of its
      examples against sockets of its own, and checks the chapter's table of answers against the
      library's codes.
    - `examples/communication/syssocket` is a runnable project in which a CODESYS program, a
      weighing station written with the `SysSock` calls, talks over TCP to a scale that a second
      program of the project plays with the server's calls, with a README as specification 25
      §3.5 sets it out; a native test runs it as its README does.
    - **Native tests of the core** (`trust-runtime-core`, `sockets::codesys`): each of the 20
      causes has its code of item 6, a `Connected` block without error answers `ERR_OK`, a
      connecting one `ERR_SOCK_WOULDBLOCK`, a disabled one `ERR_SOCK_NOTCONNECTED`, and an error
      outranks the state, a connected block with a failed send answering the failure's code.
    - **Native tests of the layer's rules in the core** (`sockets::client`), each of item 2's four:
      requests that follow one another, one a scan, end in their order; the 65th waits behind
      `Busy`; a failed send shows at one write while the sends behind it go on; a close waits for
      the sends, 5 s at most. A block of the Comm library keeps the rules of §4.
    - **Native tests of the runtime** (`crates/trust-runtime/tests/syssocket.rs`), each taking
      its expected values from this section, against sockets the test runs on this computer:
      - **the names** (item 1, D1): every element has its short name, with the same type, value or
        parameters, and a program that writes the namespace before every name builds and works;
      - a client connects (`ERR_SOCK_WOULDBLOCK`, then `ERR_OK`), sends 10 bytes that the test's
        server receives whole, and receives the server's reply in order, a read smaller than the
        reply taking it in parts (items 4 and 7);
      - **sends as CODESYS programs make them** (items 2 and 7, D5, D18): three sends of one scan
        arrive whole and in their order; a program that sends in every scan is never answered
        `ERR_SOCK_WOULDBLOCK` while the peer reads; one scan's sends of 5,000 bytes are accepted up
        to 4,096, and the rest in the next scan; a peer that reads nothing ends in
        `ERR_SOCK_WOULDBLOCK`, and every accepted byte arrives, in order, once it reads; a send and
        a close in one scan deliver the bytes before the connection ends; a program that never
        reads goes on sending while its peer sends 20,000 bytes, and then reads all of them, in
        order;
      - **a name** (item 4, D16, D17): a program that resolves and connects as CODESYS programs do
        reaches a name that `connect` lists, and the block's link gives the name; a name of which
        neither itself nor the address it resolves to is listed answers
        `ERR_SECURITY_CHECKS_FAILED` at the connect, and a listed one that does not resolve
        `ERR_SOCK_HOSTNOTFOUND`; an address of four numbers gives itself; the same name
        gives the same address, and the 17th name takes the place of the one looked up longest ago,
        whose address then answers `ERR_SOCK_HOSTNOTFOUND`; after a connect that could not resolve
        its name, the name's next lookup answers `ERR_SOCK_HOSTNOTFOUND` and the one after it
        `ERR_OK`;
      - a connect to an address that `connect` does not list answers
        `ERR_SECURITY_CHECKS_FAILED` and the block's link shows `NotAllowed` with the text of §7
        (§3, §7);
      - a connect to a port nothing listens on answers `ERR_SOCK_CONNREFUSED`; a peer that closes
        after sending bytes is answered the bytes first and then `ERR_SOCK_CLOSED` (item 7);
      - a server binds, listens and accepts two clients with their addresses and ports, a third
        client is turned away, and the accepted sockets serve and close independently (item 8);
      - a datagram socket binds, receives a datagram with its sender and sends one to the
        test's socket, one datagram each (items 4 and 7);
      - **datagrams wait for `SysSockRecvFrom`** (item 7, D8): two datagrams from two senders, of
        5 and 6 bytes, that arrive while the program only polls with `SysSockSelect` and sends
        with `SysSockSendTo` are taken in their order, each with its own bytes, length and sender,
        and `SOCKET_FIONREAD` gives the length of the oldest; three datagrams that arrive across
        several polls are taken in their order; with 8 datagrams kept and 4 more waiting in the
        runtime, neither polling nor sending in every scan loses one, and all 12 are taken in their
        order; datagrams of 3,000 bytes that fill the hold are kept whole, and those that waited
        behind them are taken after them, intact;
      - **`SysSockSendTo` has the rule of `Comm.UdpSocket`'s send:** for each of an address that
        `connect` lists, one at a port it does not list, the broadcast address of a network
        entry (which only an address entry allows) and a host-name entry (which allows no
        address given as a number), the program's `SysSockSendTo` and its own
        `Comm.UdpSocket` get the same decision, a refused one is the block's `NotAllowed` with
        the text of §7, and the call that follows answers it as `ERR_SECURITY_CHECKS_FAILED`
        (§3 item 1, §6 item 3);
      - a blocking socket's call is refused with `ERR_NOT_SUPPORTED`, does nothing on the network,
        and the socket's `LastError` says why in the words of item 5; the same socket works after
        `SOCKET_FIONBIO`; `SOCKET_MSG_DONTWAIT` makes one call non-blocking (item 5);
      - `SysSockSelect` reports a socket readable when bytes are held and writable when the
        send is not busy, answers `ERR_SOCK_TIMEDOUT` without any, and refuses a timeout that
        waits without end (item 9); it reports a listener readable for a client that connected,
        sent and left before the program accepted it, which `SysSockAccept` then answers with
        its bytes (items 8 and 9);
      - a socket closed frees its slot the scan after, one closed behind a send once a later
        `SysSockCreate` has asked its block, 16 sockets at once are the most, and the 17th answers
        `ERR_SOCK_NOBUFFER` (item 3);
      - the library's calls with a handle that is none, a length of 0, a family or protocol that is
        refused, answer the codes of item 4.
