# UDP Socket: A Tank Asks Its Level Transmitter

A tank's monitor asks its level transmitter for the level once a second over UDP, and says when the
transmitter goes quiet. You learn how a program sends and receives datagrams with `Comm.UdpSocket`,
why a datagram is a whole message that can still be lost without a word, and what the runtime shows
of each datagram.

## What you learn

- `[runtime.sockets]` in `runtime.toml` names what the program's socket blocks may reach. A
  `Comm.UdpSocket` that receives on a port needs that port in `listen`, and each host and port that
  it sends to needs an entry in `connect`, except the sender of a datagram that it took: its answer
  needs none, as a TCP server's answer to its client needs none. A block that tries anything else
  fails with `NotAllowed`, and its error names the entry to add.
- A `Comm.UdpSocket` is open while `Enable` is TRUE. A rising edge of `Send` sends the first
  `TxLength` bytes of `TxBuffer` as one datagram to `RemoteHost` and `RemotePort`. Before each
  scan, the runtime puts the next datagram that arrived into `RxBuffer`, with its length in
  `Received` and where it came from in `FromHost` and `FromPort`.
- A datagram is a message: one send gives one whole datagram, and one write gives the program one
  whole datagram, so the program needs no line's end to find where a reply stops. UDP has no
  connection, so nothing tells the sender when a datagram is lost or the receiver is gone. The
  program notes it as a reply that does not come.
- `trust-runtime ctl traffic` lists each datagram with the address and port it came from or went
  to, and `ctl events` and `ctl diagnose` show the socket's own history and test it step by step.

## What you need

- `trust-runtime`, from the truST extension for VS Code or a release archive, and two terminals.
- Nothing else: the project simulates the level transmitter itself. A second program,
  `LevelTransmitter`, plays it with a second `Comm.UdpSocket` on this computer's loopback address,
  `127.0.0.1`, port 4002. The tank's own socket receives on port 4001.
- About 20 minutes.

## Step by step

1. Open a terminal in `examples/communication/udp_socket` and build the project:

    ```text
    trust-runtime build --project . --sources src
    ```

    It writes the program's image, here on an x86-64 Linux computer, and then names the image's
    memory figure, the key that signed it and its five sources:

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 65316 bytes: code 18547, read-only data 32, starting memory 2496
    ```

    The sources are the three files of `src` and the two libraries that `trust-lsp.toml` names:
    `Comm`, whose blocks the programs use, and `Alarm`, which `Comm.Link` uses. Both are copied
    unchanged into `libraries/`, so that the example stands on its own.

2. Open `src/main.st`. The program `TankMonitor`, which `src/config.st` runs as `Tank`,
    opens a socket and asks the transmitter for the level:

    ```iecst
    AskTimer(IN := Asker.Ready AND NOT AskTimer.Q, PT := T#1s);
    Asker(Enable := TRUE, LocalHost := '127.0.0.1', LocalPort := 4001,
          RemoteHost := '127.0.0.1', RemotePort := 4002, TxLength := 1, Send := AskTimer.Q,
          RxBuffer := Reply, TxBuffer := Request);
    ```

    `Request` holds the one byte of the request: the letter `L` (`16#4C`). The socket receives on
    port 4001, and each request goes to port 4002. While the socket is open, `AskTimer.Q` is TRUE
    for one scan about once a second, and each of its rising edges sends the request. The
    transmitter answers each request with one datagram that holds the level in millimetres as
    decimal digits, such as `1250`.

3. Open `runtime.toml`. Its section `[runtime.sockets]` lists what the socket blocks may reach:

    ```toml
    [runtime.sockets]
    connect = ["127.0.0.1:4002"]
    listen = ["127.0.0.1:4001", "127.0.0.1:4002"]
    ```

    `listen` allows a socket to receive on a port: the tank's socket on 4001 and the simulated
    transmitter's on 4002, each on the loopback address only, which nothing outside this computer
    can reach. `connect` allows where a send goes: the tank sends to port 4002. The transmitter
    answers to port 4001, the port that the request came from, and an answer to the sender of a
    datagram needs no entry. Check the configuration:

    ```text
    trust-runtime validate --project .
    ```

    It answers `Project ok`.

4. Start the runtime, and leave it running:

    ```text
    trust-runtime run --project .
    ```

5. In the second terminal, read the socket, the level and where the replies come from:

    ```text
    trust-runtime ctl --project . read Tank.Asker.Ready Tank.Asker.State Tank.LevelMm Tank.LevelKnown Tank.Replies Tank.AnsweredBy
    ```

    ```text
    scan=41 time_ns=4100114732 state=running quality=good
    Tank.Asker.Ready : BOOL = true
    Tank.Asker.State : Comm.LinkState = "Connected"
    Tank.LevelMm : UDINT = 0
    Tank.LevelKnown : BOOL = true
    Tank.Replies : UDINT = 2
    Tank.AnsweredBy : STRING[40] = "127.0.0.1:4002"
    ```

    The socket is open. `Replies` counts the whole replies, about one more each second, and
    `AnsweredBy` is the address and port that the latest one came from, which the block gives in
    `FromHost` and `FromPort`. The tank has no level yet: the simulated transmitter reads 0 mm.

6. See how the sockets began:

    ```text
    trust-runtime ctl --project . events --limit 4
    ```

    Its answer is one line of JSON. Its events, the newest first, are here each on a line of its
    own:

    ```text
    {"event":"connected","link":"udp:Transmitter.Socket","local":"127.0.0.1:4002","peer":"127.0.0.1, port 4002","time_ns":200136895,"type":"socket"}
    {"event":"connected","link":"udp:Tank.Asker","local":"127.0.0.1:4001","peer":"127.0.0.1, port 4001","time_ns":200136895,"type":"socket"}
    ```

    A UDP socket has no connection to make, so `connected` says that the socket opened: `local` is
    the address and port it receives on, and `peer` says the same in words. A send is no event.

7. Put 1,250 mm in the tank. The simulated transmitter reads its level in millimetres from the
    input `%IW2`:

    ```text
    trust-runtime ctl --project . io-write %IW2 1250
    trust-runtime ctl --project . read Tank.LevelMm Tank.Replies Tank.AnsweredBy Tank.AskerLink.Detail
    ```

    ```text
    scan=62 time_ns=6200081762 state=running quality=good
    Tank.LevelMm : UDINT = 1250
    Tank.Replies : UDINT = 4
    Tank.AnsweredBy : STRING[40] = "127.0.0.1:4002"
    Tank.AskerLink.Detail : STRING[120] = "127.0.0.1, port 4001, open 6 s, 7 B in, 4 B out"
    ```

    The link's `Detail` says where the socket receives, how long it has been open and what its
    datagrams carried: 4 requests of 1 byte went out, and 7 bytes came in, three replies of one
    byte, `0`, and the reply `1250`.

8. Look at each datagram:

    ```text
    trust-runtime ctl --project . traffic udp:Tank.Asker
    ```

    ```text
    1 2026-12-16T06:08:23.392769Z {"event":"connected","link":"udp:Tank.Asker","local":"127.0.0.1:4001","peer":"127.0.0.1, port 4001"}
    3 2026-12-16T06:08:24.591269Z cycle 13 out to 127.0.0.1:4002 1 4c |L|
    5 2026-12-16T06:08:24.891499Z cycle 16 in from 127.0.0.1:4002 1 30 |0|
    7 2026-12-16T06:08:25.891295Z cycle 26 out to 127.0.0.1:4002 1 4c |L|
    9 2026-12-16T06:08:26.191445Z cycle 30 in from 127.0.0.1:4002 1 30 |0|
    11 2026-12-16T06:08:27.191183Z cycle 39 out to 127.0.0.1:4002 1 4c |L|
    13 2026-12-16T06:08:27.491640Z cycle 42 in from 127.0.0.1:4002 1 30 |0|
    15 2026-12-16T06:08:28.393924Z cycle 52 out to 127.0.0.1:4002 1 4c |L|
    17 2026-12-16T06:08:28.691457Z cycle 54 in from 127.0.0.1:4002 4 31 32 35 30 |1250|
    ```

    Each line is one piece of the traffic: its number, its time, the scan it belongs to, the
    direction with the address and port of the other end, the length, the bytes in hexadecimal and
    as text. Each datagram is one piece: the request `L` (`4c`) goes out to the transmitter's
    port, the reply comes in from it about 0.3 s later, and the reply that holds `1250` is one
    piece of 4 bytes, never two. The times are those of your own run.

9. Switch the transmitter off with the input `%IX0.0`, wait 5 s, and read what the tank knows:

    ```text
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read Tank.LevelKnown Tank.LevelMm Tank.Asker.State Tank.AskerLink.State Tank.Silence.Q
    ```

    ```text
    scan=113 time_ns=11300151486 state=running quality=good
    Tank.LevelKnown : BOOL = false
    Tank.LevelMm : UDINT = 1250
    Tank.Asker.State : Comm.LinkState = "Connected"
    Tank.AskerLink.State : Comm.LinkState = "Connected"
    Tank.Silence.Q : BOOL = true
    ```

    The tank says that its level is unknown, since no reply came for 3 s, but the socket and its
    link are still `Connected`. The socket is open, and UDP tells the sender nothing about
    the datagrams that nobody answers. Only the program's own protocol, a request and its reply,
    shows that the transmitter is gone. That is why the program times the replies itself, with
    `Silence`.

10. Ask the runtime about the socket, step by step:

    ```text
    trust-runtime ctl --project . diagnose udp:Tank.Asker
    ```

    ```text
    list        ok        0 ms  allowed by "127.0.0.1:4001"; allowed by "127.0.0.1:4002"
    route       ok        0 ms  127.0.0.1 from 127.0.0.1
    port        ok        0 ms  not tested: UDP has no connection to try
    connection  ok        0 ms  open since 2026-12-16T06:08:23.491070Z on 127.0.0.1, port 4001, last in 2026-12-16T06:08:28.691457Z, last out 2026-12-16T06:08:33.291187Z; 1 connection, 0 failures, 7 B in, 8 B out, 0 datagrams dropped
    The socket is open on 127.0.0.1, port 4001.
    ```

    The diagnosis names the entries that allow the socket and its destination, finds the route to
    the transmitter's address, and sends no datagram: UDP has no connection that a test could try.
    It reports the socket as it is: open, with the time of the last datagram each way. The last
    datagram in came about 5 s before the last one out, which is the transmitter's silence.

11. Switch the transmitter on again, and read a few seconds later:

    ```text
    trust-runtime ctl --project . io-write %IX0.0 false
    trust-runtime ctl --project . read Tank.LevelKnown Tank.LevelMm Tank.Replies
    ```

    ```text
    scan=144 time_ns=14400149483 state=running quality=good
    Tank.LevelKnown : BOOL = true
    Tank.LevelMm : UDINT = 1250
    Tank.Replies : UDINT = 6
    ```

    The next request that the transmitter hears gets its reply, and the tank knows its level
    again. Nothing was reconnected: the socket never closed.

12. Stop the runtime:

    ```text
    trust-runtime ctl --project . shutdown --exit
    ```

## What happened

**The allow lists.** The program decides where a socket receives, with `LocalHost` and
`LocalPort`, and where it sends, with `RemoteHost` and `RemotePort`. `runtime.toml` decides what
it may do: the runtime checks the port a socket opens on against `listen`, and the destination of
each send against `connect`. So whoever commissions the machine sees in one file every port that
the program opens and every device that it talks to, and a program cannot reach a computer that
the file leaves out.

**The request and the reply.** A rising edge of `Send`, as the block sees it when it is called,
sends the first `TxLength` bytes of `TxBuffer` as one datagram. `Busy` stays TRUE until the
runtime has handed it to the network, and then `Done` is TRUE for one scan. Before each scan, the
runtime puts the oldest datagram that arrived and that no write has given the program yet into
`RxBuffer`, from its first element, with its length in `Received`, and says in `FromHost` and
`FromPort` where it came from. A scan with no datagram gets `Received` 0, `FromHost` empty and
`FromPort` 0.

**The answer goes to the sender.** The simulated transmitter does not know the tank's address. It
answers each request to the `FromHost` and `FromPort` of the datagram it just took
(`src/level_transmitter.st`). That answer needs no entry of `connect`: a socket's send to the
address and port of a datagram that it took answers that datagram's sender, as a TCP server
answers its client on the connection that the client opened. The runtime keeps the newest 64
senders of each socket until the socket closes. `trust-runtime ctl --project . diagnose
udp:Transmitter.Socket` says so in its first line, the step `list`:

```text
list        ok        0 ms  allowed by "127.0.0.1:4002"; answers 127.0.0.1:4001, which sent a datagram
```

Every other destination needs its entry, another port of the same host too. A datagram's sender
can be forged, so a program answers only the requests that it expects, as the transmitter answers
only a request that starts with `L`.

**The message.** UDP delivers each datagram whole or not at all, and the borders of the messages
stay: the reply `1250` is one write of 4 bytes, and the tank needs no line's end and no length to
know where it stops. That is the difference from the TCP client, which collects the bytes of a
reply until its end (`examples/communication/tcp_client`). The price is that UDP promises nothing
else: a datagram can be lost, doubled or late, and nobody says so.

**The link.** Each socket block is a link, named by its kind and its instance path:
`udp:Tank.Asker`, and `udp:Transmitter.Socket` for the simulated transmitter's. `AskerLink`, a
`Comm.Link` with that name, gives the link's `State`, `LastError` and `Detail` to the program.
For a UDP socket, `Connected` says that the socket is open. It cannot say that the other end
answers, so the tank watches for the replies itself. Devices & Connections in VS Code shows the
same link as a `UDP socket` with the role `PEER`, and `ctl events` keeps its history: when the
socket opened and closed and why.

## Try it yourself

- Let the network choose the tank's port: in `src/main.st`, change `LocalPort := 4001` to
  `LocalPort := 0`, build the project again and start the runtime. A socket with `LocalPort` 0
  needs no entry in `listen`, and it takes only datagrams from the hosts and ports that `connect`
  allows, here the transmitter's. The transmitter answers the port that the network chose, which
  needs no entry either, so the tank gets its replies as before. Read them with `trust-runtime
  ctl --project . read Tank.Replies Tank.LevelKnown Transmitter.Requester
  Transmitter.RequesterPort`:

    ```text
    scan=51 time_ns=5100341670 state=running quality=good
    Tank.Replies : UDINT = 3
    Tank.LevelKnown : BOOL = true
    Transmitter.Requester : STRING[80] = "127.0.0.1"
    Transmitter.RequesterPort : UINT = 38974
    ```

  `RequesterPort` is the port that the network chose in this run, so yours differs. `trust-runtime
  ctl --project . diagnose udp:Tank.Asker` shows the socket as it opened, on that port, and that
  its `LocalPort` 0 needs no entry:

    ```text
    list        ok        0 ms  LocalPort 0 needs no entry; allowed by "127.0.0.1:4002"
    route       ok        0 ms  127.0.0.1 from 127.0.0.1
    port        ok        0 ms  not tested: UDP has no connection to try
    connection  ok        0 ms  open since 2026-12-16T16:07:42.315468Z on 127.0.0.1, port 38974, last in 2026-12-16T16:07:46.215571Z, last out 2026-12-16T16:07:45.915767Z; 1 connection, 0 failures, 3 B in, 3 B out, 0 datagrams dropped
    The socket is open on 127.0.0.1, port 38974.
    ```

  Change `LocalPort` back to 4001 and build again.

- Answer another port: in `src/level_transmitter.st`, change `RequesterPort := Socket.FromPort;`
  to `RequesterPort := 4003;`, build the project again and start the runtime. Port 4003 sent
  nothing, and no entry of `connect` names it, so each answer is refused, and the tank hears
  nothing. `trust-runtime ctl --project . read Transmitter.Socket.Error Transmitter.Socket.ErrorID
  Transmitter.Socket.LastError Tank.Replies Tank.LevelKnown` shows it:

    ```text
    scan=54 time_ns=5400651021 state=running quality=good
    Transmitter.Socket.Error : BOOL = true
    Transmitter.Socket.ErrorID : Comm.SocketError = "NotAllowed"
    Transmitter.Socket.LastError : STRING[120] = "not allowed: 127.0.0.1:4003 is not in [runtime.sockets] connect"
    Tank.Replies : UDINT = 0
    Tank.LevelKnown : BOOL = false
    ```

  The error names the destination and the list that would have to name it. Change the line back to
  `RequesterPort := Socket.FromPort;` and build again.

- Play the transmitter yourself, on Linux or macOS: switch the simulated transmitter off
  (`trust-runtime ctl --project . io-write %IX0.0 true`), and listen on its port with
  `nc -u -l 127.0.0.1 4002`. `nc` prints the tank's request, `L`, about once a second. Type `1500`
  and press Enter: `Tank.LevelMm` reads 1500. The tank takes the digits of the datagram and
  ignores the rest, so the line's end that Enter sends does no harm. Stop `nc` with Ctrl+C, and
  after 3 s the tank says that its level is unknown, with the socket still `Connected`.

## Reference

- Specification 49, TCP and UDP for Structured Text: what a program may reach (§3),
  `Comm.UdpSocket` (§6), the errors (§7), the events and the traffic (§8) and the links (§9).
- The Comm library guide, its chapter *UDP Socket*.
- `[runtime.sockets]` in the `runtime.toml` reference, and the `trust-runtime ctl` commands `read`,
  `io-write`, `events`, `traffic` and `diagnose`, in the reference of the documentation.
