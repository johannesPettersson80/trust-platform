# SysSocket: A CODESYS Weighing Station Asks Its Scale

A weighing station written with the socket calls of CODESYS's `SysSocket` library asks its scale for
the weight over TCP, loses the scale and finds it again. You learn how CODESYS socket code runs on
truST as it is, why each call is made once a scan, and what the runtime shows of the sockets that the
calls make.

## What you learn

- The `SysSocket` library gives the calls of CODESYS's library of that name, with CODESYS's types,
  constants and result codes, each with its namespace or without it. A project with
  `vendor_profile = "codesys"` that adds the library builds the socket code of a CODESYS project as
  it is, with non-blocking sockets.
- Each socket that the calls make is one of truST's socket blocks. `[runtime.sockets]` in
  `runtime.toml` names what the sockets may reach, and a call that tries anything else answers
  `ERR_SECURITY_CHECKS_FAILED`.
- A socket never waits for the network. The program makes it non-blocking with `SysSockIoctl` and
  `SOCKET_FIONBIO`, makes each call once a scan, and acts on the answer: `ERR_OK`,
  `ERR_SOCK_WOULDBLOCK` for "not yet", or the code of a failure.
- TCP carries a stream of bytes, not messages: a reply can come in parts. So the program collects
  the bytes until the reply's end, here the line's end.
- When the scale goes away, the calls answer why, in CODESYS's codes. The socket is a link of the
  runtime, as a `Comm.TcpClient` is: `trust-runtime ctl events` keeps its history, and
  `trust-runtime ctl diagnose` reads it.

## What you need

- `trust-runtime`, from the truST extension for VS Code or a release archive, and two terminals.
- Nothing else: the project simulates the scale itself. A second program, `ScaleDevice`, plays the
  scale with the server's side of the same calls, `SysSockBind`, `SysSockListen` and
  `SysSockAccept`, on this computer's loopback address, `127.0.0.1`, port 4001.
- About 20 minutes.

## Step by step

1. Open a terminal in `examples/communication/syssocket` and build the project:

    ```text
    trust-runtime build --project . --sources src
    ```

    It writes the program's image, here on an x86-64 Linux computer, and then names the image's
    memory figure, the key that signed it and its seventeen sources:

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 620332 bytes: code 111533, read-only data 330, starting memory 306504
    ```

    The sources are the four files of `src` and the three libraries that `trust-lsp.toml` names:
    `SysSocket`, which gives the calls, `Comm`, whose blocks the calls' sockets are made of, and
    `Alarm`, which `Comm` uses. All three are copied unchanged into `libraries/`, so that the
    example stands on its own. The starting memory is large for a program of this size, since the
    library keeps the buffers of its 16 sockets; `SlotCount`, `BatchSize`, `HoldSize`, `QueueDepth`
    and `NameCount` at the top of `libraries/syssocket/src/slots.st` set them.

2. Open `src/main.st`. The program `WeighingStation`, which `src/config.st` runs as `Station`,
    works in steps, and `Step` says which. Step 0 makes the socket, non-blocking, and the scale's
    address:

    ```iecst
    Socket := SysSockCreate(SOCKET_AF_INET, SOCKET_STREAM, SOCKET_IPPROTO_TCP, ADR(Result));
    IF Socket <> RTS_INVALID_HANDLE THEN
        SysSockIoctl(Socket, SOCKET_FIONBIO, ADR(NonBlocking));
        ScaleAddress.sin_family := SOCKET_AF_INET;
        ScaleAddress.sin_port := SysSockHtons(4001);
        ScaleAddress.sin_addr.ulAddr := SysSockHtonl(SOCKET_INADDR_LOOPBACK);
        Step := 1;
    END_IF;
    ```

    `SysSockCreate` answers the socket's handle, `RTS_INVALID_HANDLE` when it cannot make one. A
    CODESYS socket blocks until `SysSockIoctl` with `SOCKET_FIONBIO` says otherwise, and a call that
    would wait for the network on a blocking socket is refused here (*Try it yourself*). The
    address is the scale's: IPv4, port 4001 and the loopback address, each in network byte order,
    as a CODESYS program writes them.

3. Step 1 connects, and step 2 asks. Each is one call a scan:

    ```iecst
    Result := SysSockConnect(Socket, ADR(ScaleAddress), SIZEOF(ScaleAddress));
    IF Result = Errors.ERR_OK THEN
        Failure := Errors.ERR_OK;
        Step := 2;
    ELSIF Result <> Errors.ERR_SOCK_WOULDBLOCK THEN
        Failure := Result;
        Step := 3;
    END_IF;
    ```

    The first `SysSockConnect` starts the connection and answers `ERR_SOCK_WOULDBLOCK`, 16#206,
    "not yet". The runtime connects between the scans, and each call after that asks how it went:
    `ERR_OK` once the connection stands, or the code of the failure, which the station keeps in
    `Failure`. While the connection stands, step 2 sends the request about once a second, takes the
    bytes that came, and hands them to `LineReader`, which collects them into lines:

    ```iecst
    AskTimer(IN := NOT AskTimer.Q, PT := T#1s);
    IF AskTimer.Q THEN
        SysSockSend(Socket, ADR(Request), SIZEOF(Request), SOCKET_MSG_NONE, ADR(Result));
    END_IF;
    Received := SysSockRecv(Socket, ADR(Reply), SIZEOF(Reply), SOCKET_MSG_NONE, ADR(Result));
    Reader(Bytes := Reply, Count := __XINT_TO_DINT(Received), Clear := FALSE);
    ```

    `Request` holds the three bytes of the request: the letter `W` and the line's end, CR and LF
    (`16#57, 16#0D, 16#0A`). The scale answers each request with its reading and the line's end,
    such as `+0012.345 kg` CR LF. When a call answers anything but `ERR_OK` or
    `ERR_SOCK_WOULDBLOCK`, the station keeps the code in `Failure`, and step 3 closes the socket
    and clears the weight, so that nobody goes on with a weight that the scale no longer gives:

    ```iecst
    SysSockClose(Socket);
    Socket := RTS_INVALID_HANDLE;
    Reader(Bytes := Reply, Count := 0, Clear := TRUE);
    Weight := '';
    Step := 4;
    ```

    `Clear := TRUE` empties the reader of a line that the lost scale left half written, and the
    `Clear := FALSE` of step 2 takes it back, since an input that a call leaves out keeps its last
    value. Step 4 waits 2 s, and step 0 makes a new socket.

4. Open `runtime.toml`. Its section `[runtime.sockets]` lists what the sockets may reach:

    ```toml
    [runtime.sockets]
    connect = ["127.0.0.1:4001"]
    listen = ["127.0.0.1:4001"]
    ```

    The station's socket may connect to port 4001 of `127.0.0.1`, and the simulated scale's socket
    may listen on that port of that address only, which nothing outside this computer can reach.
    Check the configuration:

    ```text
    trust-runtime validate --project .
    ```

    It answers `Project ok`.

5. Start the runtime, and leave it running:

    ```text
    trust-runtime run --project .
    ```

6. In the second terminal, read the station:

    ```text
    trust-runtime ctl --project . read Station.Step Station.Weight Station.Replies Station.Failure
    ```

    ```text
    scan=22 time_ns=2227349752 state=running quality=good
    Station.Step : INT = 2
    Station.Weight : STRING[40] = "+0000.000 kg"
    Station.Replies : UDINT = 1
    Station.Failure : UDINT = 0
    ```

    The station is in step 2, connected, and the scale carries no load yet. `Replies` counts the
    whole replies, about one more each second, and `Failure` is 0, `ERR_OK`.

7. The library keeps a table of the program's sockets, and each socket is a block of the runtime.
    Read the kinds of the first four, and the state of the station's block:

    ```text
    trust-runtime ctl --project . read 'SysSocket.Tcp[1].State' 'SysSocket.Info[1].Kind' 'SysSocket.Info[2].Kind' 'SysSocket.Info[3].Kind' 'SysSocket.Info[4].Kind'
    ```

    ```text
    scan=23 time_ns=2300515117 state=running quality=good
    SysSocket.Tcp[1].State : Comm.LinkState = "Connected"
    SysSocket.Info[1].Kind : SysSocket.SlotKind = "Stream"
    SysSocket.Info[2].Kind : SysSocket.SlotKind = "Listener"
    SysSocket.Info[3].Kind : SysSocket.SlotKind = "Stream"
    SysSocket.Info[4].Kind : SysSocket.SlotKind = "Waiting"
    ```

    Socket 1 is the station's, and `SysSocket.Tcp[1]` is its block. The scale made socket 2, the
    listener. With its backlog of 1 the library keeps one more socket, 3, waiting for a client. When
    the station connected, `SysSockAccept` turned socket 3 into the connection with the station, and
    the library made socket 4 wait for the next client. A socket takes the lowest free number, so
    the numbers on your screen can differ when the sockets are made in another order.

8. See how the connection began:

    ```text
    trust-runtime ctl --project . events
    ```

    Its answer is one line of JSON. Its events, the newest first, are here each on a line of its
    own:

    ```text
    {"event":"listening","link":"tcp_server:SysSocket.Srv[4]","peer":"127.0.0.1, port 4001","time_ns":501687065,"type":"socket"}
    {"event":"connected","link":"tcp_server:SysSocket.Srv[3]","local":"127.0.0.1:4001","peer":"127.0.0.1:39430","time_ns":300095868,"type":"socket"}
    {"event":"connected","link":"tcp:SysSocket.Tcp[1]","local":"127.0.0.1:39430","peer":"127.0.0.1:4001","time_ns":300095868,"type":"socket"}
    {"event":"listening","link":"tcp_server:SysSocket.Srv[3]","peer":"127.0.0.1, port 4001","time_ns":200257478,"type":"socket"}
    ```

    From the oldest: the waiting socket 3 listened on port 4001. Then the station's connection
    came, and the same connection is two links, one at each end: `tcp:SysSocket.Tcp[1]` is the
    station's socket, which the computer connected from port 39430, and `tcp_server:SysSocket.Srv[3]`
    is the scale's side of it. A moment later the scale accepted the client, and the replacement
    for the waiting socket, 4, listened for the next. The links are named as those of the `Comm`
    blocks are, by their kind and the place of the block, so every command that takes a link takes
    these.

9. Put 12.345 kg on the scale. The simulated scale reads its load in grams from the input `%IW2`:

    ```text
    trust-runtime ctl --project . io-write %IW2 12345
    trust-runtime ctl --project . read Station.Weight Station.Replies
    ```

    ```text
    scan=688 time_ns=68800253605 state=running quality=good
    Station.Weight : STRING[40] = "+0012.345 kg"
    Station.Replies : UDINT = 54
    ```

10. Switch the scale off with the input `%IX0.0`, and read at once what the station knows:

    ```text
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read Station.Step Station.Failure Station.Weight
    ```

    ```text
    scan=701 time_ns=70100276320 state=running quality=good
    Station.Step : INT = 4
    Station.Failure : UDINT = 529
    Station.Weight : STRING[40] = ""
    ```

    The scale closed the connection. The station's `SysSockRecv` answered 529, 16#211,
    `ERR_SOCK_CLOSED`, and `Failure` holds it, in decimal as `ctl read` prints it. Step 3 closed
    the socket and cleared the weight, so the station has none, and step 4 waits 2 s for its next
    attempt. The socket's block says the same in its own words:

    ```text
    trust-runtime ctl --project . read 'SysSocket.Tcp[1].State' 'SysSocket.Tcp[1].ErrorID' 'SysSocket.Tcp[1].LastError'
    ```

    ```text
    scan=702 time_ns=70200594557 state=running quality=good
    SysSocket.Tcp[1].State : Comm.LinkState = "Disabled"
    SysSocket.Tcp[1].ErrorID : Comm.SocketError = "ClosedByPeer"
    SysSocket.Tcp[1].LastError : STRING[120] = "closed by 127.0.0.1:4001"
    ```

    The station closed the socket, so its block is switched off, `Disabled`, and keeps the words of
    how the connection ended. Ask the runtime what it knows of the link:

    ```text
    trust-runtime ctl --project . diagnose tcp:SysSocket.Tcp[1]
    ```

    ```text
    connection  failed    0 ms  Disabled; closed by 127.0.0.1:4001; 1 connection, 1 failure, 770 B in, 165 B out
    The block is switched off.
    ```

    A block that is switched off has no connection to test, so the diagnosis gives the block's last
    words and its counters, and says why it stops there. The command ends with 1, since a step
    failed. Read again a few seconds later:

    ```text
    trust-runtime ctl --project . read Station.Step Station.Failure 'SysSocket.Tcp[1].ErrorID' 'SysSocket.Tcp[1].LastError'
    ```

    ```text
    scan=736 time_ns=73600099798 state=running quality=good
    Station.Step : INT = 4
    Station.Failure : UDINT = 521
    SysSocket.Tcp[1].ErrorID : Comm.SocketError = "Refused"
    SysSocket.Tcp[1].LastError : STRING[120] = "connection refused by 127.0.0.1:4001 (os error 111)"
    ```

    Every 2 s the station makes a new socket and tries again, and since nothing listens on the
    port, the computer refuses the connection. The call answers 521, 16#209,
    `ERR_SOCK_CONNREFUSED`, the socket's block names the cause as `Refused`, and the station closes
    the socket again.

11. Switch the scale on again, and read a few seconds later:

    ```text
    trust-runtime ctl --project . io-write %IX0.0 false
    trust-runtime ctl --project . read Station.Step Station.Failure Station.Weight Station.Replies
    ```

    ```text
    scan=760 time_ns=76000235678 state=running quality=good
    Station.Step : INT = 2
    Station.Failure : UDINT = 0
    Station.Weight : STRING[40] = "+0012.345 kg"
    Station.Replies : UDINT = 56
    ```

    The station connected at its next attempt, by itself, and `Failure` is 0 again.

12. Read the newest events:

    ```text
    trust-runtime ctl --project . events --limit 6
    ```

    ```text
    {"event":"listening","link":"tcp_server:SysSocket.Srv[4]","peer":"127.0.0.1, port 4001","time_ns":74702898193,"type":"socket"}
    {"event":"connected","link":"tcp_server:SysSocket.Srv[2]","local":"127.0.0.1:4001","peer":"127.0.0.1:59640","time_ns":74500101734,"type":"socket"}
    {"event":"connected","link":"tcp:SysSocket.Tcp[3]","local":"127.0.0.1:59640","peer":"127.0.0.1:4001","time_ns":74500101734,"type":"socket"}
    {"event":"listening","link":"tcp_server:SysSocket.Srv[2]","peer":"127.0.0.1, port 4001","time_ns":74000108360,"type":"socket"}
    {"attempts":1,"error":"Refused","event":"failed","link":"tcp:SysSocket.Tcp[1]","peer":"127.0.0.1:4001","text":"connection refused by 127.0.0.1:4001 (os error 111)","time_ns":71900106849,"type":"socket"}
    {"bytes_in":770,"bytes_out":165,"error":"ClosedByPeer","event":"closed","link":"tcp:SysSocket.Tcp[1]","local":"127.0.0.1:39430","open_ms":68900,"peer":"127.0.0.1:4001","text":"closed by 127.0.0.1:4001","time_ns":69200966041,"type":"socket"}
    ```

    From the oldest: the station's connection ended with `ClosedByPeer` after 68.9 s open, with
    the bytes each way, and its first attempt after that was refused. The scale listened again, and
    the station connected. The sockets of that attempt have other numbers than the first ones, the
    station's `Tcp[3]` and the scale's `Srv[2]`, since each socket takes the lowest slot that is
    free when it is made; so read the numbers from the events, not from this page. The attempts
    between the first and the last are counted, not listed: a link records an event of a kind at
    once, and for a minute after it counts the further events of that kind. When the minute ends,
    it records the last of them with how many came, as `repeats`. So a scale that is away all
    night leaves a few events, not thousands. And if you switch the scale off within a minute of
    the start, the events of this step may come only when the start's minute ends, with their
    `repeats`.

13. Stop the runtime:

    ```text
    trust-runtime ctl --project . shutdown --exit
    ```

## What happened

**One call a scan.** A CODESYS socket blocks by default: its call waits inside for the network. A
truST scan never waits for the network, so the library takes non-blocking sockets only.
`SysSockIoctl` with `SOCKET_FIONBIO` makes a socket non-blocking, as in CODESYS, and a call that
cannot answer yet answers `ERR_SOCK_WOULDBLOCK`. The program calls again in a later scan, and the
runtime, which does the network's work between the scans, has brought the answer by then. That is
why the station's `SysSockConnect` answers `ERR_SOCK_WOULDBLOCK` first and `ERR_OK` after the
connection stands, and why each step makes its calls once a scan.

**The allow lists.** The program decides where it connects, with the address it gives
`SysSockConnect`, and `runtime.toml` decides what it may reach: the runtime checks each attempt
against `[runtime.sockets]`, for the sockets of these calls as for the blocks of `Comm`. So whoever
commissions the machine sees in one file every device that the program talks to, and a program
cannot reach a computer that the file leaves out.

**The codes.** The station keeps the code of a failure in `Failure`, and each cause that a socket
block names with `ErrorID` has its code in CODESYS's numbers:

| `Failure` | CODESYS's result | The block's `ErrorID` | What to check |
|---|---|---|---|
| 521, 16#209 | `ERR_SOCK_CONNREFUSED` | `Refused` | nothing listens on that port of the host: whether the device's server is switched on, and whether the port is right |
| 529, 16#211 | `ERR_SOCK_CLOSED` | `ClosedByPeer` | the peer's own log: its limit of connections, a request it refused, an idle timeout |
| 57, 16#39 | `ERR_SECURITY_CHECKS_FAILED` | `NotAllowed` | the entry to add to `runtime.toml`, which the block's text names |
| 24, 16#18 | `ERR_NOT_SUPPORTED` | none: the call was refused | the socket is still blocking: its words are in `SysSocket.Info[n].LastError` |

A text whose cause the operating system reported ends with that system's own code: `(os error 111)`
is Linux's code for a refused connection, and Windows and macOS give their own. The whole table of
codes is in specification 49, section 14 item 6.

**The sockets are blocks.** Each socket that `SysSockCreate` makes is one of truST's socket blocks,
kept in the library's tables: a stream socket that connects is a `Comm.TcpClient`, `SysSocket.Tcp[n]`,
and a socket that a listener accepted is the server block that waited for it,
`SysSocket.Srv[n]`. So everything that holds for those blocks holds here: the allow lists, the
causes and texts of the errors, the events of `ctl events` and the traffic of `ctl traffic`. The
number `n` is the socket's slot, and a socket takes the lowest slot that is free.

**The closed socket.** The station closes the socket of a connection that failed or ended, as a
CODESYS program does. The block of a closed socket is switched off, so `diagnose` has no connection
to test, and gives what the block kept: its last words and its counters.

**The server.** `ScaleDevice` makes the same calls from the other side. `SysSockBind` gives the
listening socket its address, and `SysSockListen`, with a backlog of 1, makes the library keep one
more socket waiting for a client. `SysSockAccept` answers `RTS_INVALID_HANDLE` with
`ERR_SOCK_WOULDBLOCK` until a client has connected, and then the client's socket, with its address.
The scale serves one client at a time: it closes a connection that ended, and accepts the next one.

**The stream.** TCP delivers the bytes in order, but without the borders of the messages. The
simulated scale sends a reading in one piece, and it usually arrives in one piece, but a real scale,
or a converter between a serial scale and the network, can send it in parts, and then a call of
`SysSockRecv` gives a part. So the station does not take the bytes of one call for a reply.
`LineReader` appends each byte to a part, drops CR, and at LF, the line's end, makes the part the
line and counts it. `Weight` is set only from a whole line, so it is never half a reading, however
the bytes come.

## Try it yourself

- Leave the station's entry out: write `connect = []` in `runtime.toml` and start the runtime again.
  No build is needed, since the runtime reads `runtime.toml` when it starts. `validate` still
  answers `Project ok`, since the program gives the address only when it runs. The station's first
  attempt is refused with 57, `ERR_SECURITY_CHECKS_FAILED`, and the block names the entry to add:

    ```text
    trust-runtime ctl --project . read Station.Failure 'SysSocket.Tcp[1].ErrorID' 'SysSocket.Tcp[1].LastError'
    ```

    ```text
    scan=11 time_ns=1100315208 state=running quality=good
    Station.Failure : UDINT = 57
    SysSocket.Tcp[1].ErrorID : Comm.SocketError = "NotAllowed"
    SysSocket.Tcp[1].LastError : STRING[120] = "not allowed: 127.0.0.1:4001 is not in [runtime.sockets] connect"
    ```

- Leave the call that makes the socket non-blocking out: delete the line
  `SysSockIoctl(Socket, SOCKET_FIONBIO, ADR(NonBlocking));` from `src/main.st`, build, and start
  again. `SysSockConnect` on a blocking socket would wait for the network, which no call may do in a
  scan, so it does nothing on the network and answers 24, `ERR_NOT_SUPPORTED`. The library says why:

    ```text
    trust-runtime ctl --project . read Station.Failure 'SysSocket.Info[1].LastError' 'SysSocket.Info[1].Refusals'
    ```

    ```text
    scan=11 time_ns=1100266224 state=running quality=good
    Station.Failure : UDINT = 24
    SysSocket.Info[1].LastError : STRING[120] = "SysSockConnect refused: the socket is blocking; make it non-blocking with SysSockIoctl and SOCKET_FIONBIO"
    SysSocket.Info[1].Refusals : UDINT = 1
    ```

- Play the scale yourself, on Linux or macOS: switch the simulated scale off
  (`trust-runtime ctl --project . io-write %IX0.0 true`), and listen on its port with
  `nc -l 127.0.0.1 4001`. Within 2 s the station connects to `nc`, which prints the station's
  request, `W`, about once a second. Type `+0001.000 kg` and press Enter: `Station.Weight` reads
  `+0001.000 kg`. The station takes a line that ends with LF alone, as Enter sends it, since it
  drops CR. Stop `nc` with Ctrl+C, and the station reports 529, `ClosedByPeer`.

## Reference

- Specification 49, TCP and UDP for Structured Text: what a program may reach (§3),
  `Comm.TcpClient` (§4), `Comm.TcpServer` (§5), the errors (§7), the events (§8), the links (§9)
  and the SysSocket layer (§14).
- The Comm library guide, its chapter *SysSocket (CODESYS)*, and the library's own manual in
  `libraries/syssocket`.
- *CODESYS And TwinCAT*, in the migration pages of the documentation, its section *CODESYS socket
  code*.
- `[runtime.sockets]` in the `runtime.toml` reference, and the `trust-runtime ctl` commands `read`,
  `io-write`, `events` and `diagnose`, in the reference of the documentation.
