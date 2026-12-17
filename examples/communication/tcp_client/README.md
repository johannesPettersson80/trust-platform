# TCP Client: A Weighing Station Asks Its Scale

A weighing station asks its scale for the weight over TCP, loses the scale and finds it again. You
learn how a program talks to a device in the device's own protocol with `Comm.TcpClient`, and how
the runtime tells you why a connection failed.

## What you learn

- `[runtime.sockets]` in `runtime.toml` names what the program's socket blocks may reach. A block
  that tries anything else fails with `NotAllowed`, and its error names the entry to add.
- A `Comm.TcpClient` keeps a connection while `Enable` is TRUE. A rising edge of `Send` sends the
  first `TxLength` bytes of `TxBuffer`, and before each scan the runtime puts the bytes that came
  into `RxBuffer`, with their number in `Received`.
- TCP carries a stream of bytes, not messages: a reply can come in parts. So the program collects
  the bytes until the reply's end, here the line's end.
- When the device goes away, `ErrorID` and `LastError` say why, and the block connects again by
  itself every `RetryTime`. `Comm.Link` raises an alarm after its delay, and
  `trust-runtime ctl events` keeps the connection's history.
- `trust-runtime ctl diagnose` tests a link step by step, from the allow list to a test connection,
  and names the cause in one sentence.

## What you need

- `trust-runtime`, from the truST extension for VS Code or a release archive, and two terminals.
- Nothing else: the project simulates the scale itself. A second program, `ScaleSimulator`, plays
  the scale with a `Comm.TcpServer` on this computer's loopback address, `127.0.0.1`, port 4001.
- About 20 minutes.

## Step by step

1. Open a terminal in `examples/communication/tcp_client` and build the project:

    ```text
    trust-runtime build --project . --sources src
    ```

    It writes the program's image, here on an x86-64 Linux computer, and then names the image's
    memory figure, the key that signed it and its five sources:

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 69444 bytes: code 23811, read-only data 62, starting memory 2232
    ```

    The sources are the three files of `src` and the two libraries that `trust-lsp.toml` names:
    `Comm`, whose blocks the programs use, and `Alarm`, which `Comm.Link` uses. Both are copied
    unchanged into `libraries/`, so that the example stands on its own.

2. Open `src/main.st`. The program `WeighingStation`, which `src/config.st` runs as `Station`,
    connects to the scale and asks it for the weight:

    ```iecst
    AskTimer(IN := Scale.Connected AND NOT AskTimer.Q, PT := T#1s);
    Scale(Enable := TRUE, Host := '127.0.0.1', Port := 4001, RetryTime := T#2s,
          TxLength := 3, Send := AskTimer.Q, RxBuffer := Reply, TxBuffer := Request);
    ```

    `Request` holds the three bytes of the request: the letter `W` and the line's end, CR and LF
    (`16#57, 16#0D, 16#0A`). While the scale is connected, `AskTimer.Q` is TRUE for one scan about
    once a second, and each of its rising edges sends the request. The scale answers each request
    with its reading and the line's end, such as `+0012.345 kg` CR LF.

3. Open `runtime.toml`. Its section `[runtime.sockets]` lists what the socket blocks may reach:

    ```toml
    [runtime.sockets]
    connect = ["127.0.0.1:4001"]
    listen = ["127.0.0.1:4001"]
    ```

    The station's client may connect to port 4001 of `127.0.0.1`, and the simulated scale's server
    may listen on that port of that address only, which nothing outside this computer can reach.
    Check the configuration:

    ```text
    trust-runtime validate --project .
    ```

    It answers `Project ok`.

4. Start the runtime, and leave it running:

    ```text
    trust-runtime run --project .
    ```

5. In the second terminal, read the station's connection and the weight:

    ```text
    trust-runtime ctl --project . read Station.Scale.Connected Station.Weight Station.Replies
    ```

    ```text
    scan=61 time_ns=6100157031 state=running quality=good
    Station.Scale.Connected : BOOL = true
    Station.Weight : STRING[40] = "+0000.000 kg"
    Station.Replies : UDINT = 2
    ```

    The scale carries no load yet. `Replies` counts the whole replies, about one more each second.

6. See how the connection began:

    ```text
    trust-runtime ctl --project . events
    ```

    Its answer is one line of JSON. Its events, the newest first, are here each on a line of its
    own:

    ```text
    {"attempts":1,"down_ms":2100,"event":"connected","link":"tcp:Station.Scale","local":"127.0.0.1:56230","peer":"127.0.0.1:4001","time_ns":2200100597,"type":"socket"}
    {"event":"connected","link":"tcp_server:Simulator.Server","local":"127.0.0.1:4001","peer":"127.0.0.1:56230","time_ns":2200100597,"type":"socket"}
    {"attempts":1,"error":"Refused","event":"failed","link":"tcp:Station.Scale","peer":"127.0.0.1:4001","text":"connection refused by 127.0.0.1:4001 (os error 111)","time_ns":200113844,"type":"socket"}
    {"event":"listening","link":"tcp_server:Simulator.Server","peer":"127.0.0.1, port 4001","time_ns":200113844,"type":"socket"}
    ```

    The station started with its simulated scale, in the same scan, and its first attempt came
    before the scale listened: it failed with `Refused`. 2 s later, its `RetryTime`, the next
    attempt connected. `connected` gives how many attempts failed before it, `attempts`, and how
    long the station was without the scale, `down_ms`. A scale in a plant is a device that is
    already on, and answers the first attempt.

7. Put 12.345 kg on the scale. The simulated scale reads its load in grams from the input `%IW2`:

    ```text
    trust-runtime ctl --project . io-write %IW2 12345
    trust-runtime ctl --project . read Station.Weight Station.Replies
    ```

    ```text
    scan=180 time_ns=18000124083 state=running quality=good
    Station.Weight : STRING[40] = "+0012.345 kg"
    Station.Replies : UDINT = 11
    ```

8. Switch the scale off with the input `%IX0.0`, and read at once what the station knows:

    ```text
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read Station.Scale.Connected Station.Scale.Error Station.Scale.ErrorID Station.Scale.LastError Station.Weight
    ```

    ```text
    scan=706 time_ns=70600100485 state=running quality=good
    Station.Scale.Connected : BOOL = false
    Station.Scale.Error : BOOL = true
    Station.Scale.ErrorID : Comm.SocketError = "ClosedByPeer"
    Station.Scale.LastError : STRING[120] = "closed by 127.0.0.1:4001"
    Station.Weight : STRING[40] = ""
    ```

    The scale closed the connection, and the station has no weight. Read again a few seconds
    later:

    ```text
    trust-runtime ctl --project . read Station.Scale.State Station.Scale.ErrorID Station.Scale.LastError Station.ScaleLink.State Station.ScaleLink.Detail
    ```

    ```text
    scan=740 time_ns=74000112024 state=running quality=good
    Station.Scale.State : Comm.LinkState = "Failed"
    Station.Scale.ErrorID : Comm.SocketError = "Refused"
    Station.Scale.LastError : STRING[120] = "connection refused by 127.0.0.1:4001 (os error 111)"
    Station.ScaleLink.State : Comm.LinkState = "Failed"
    Station.ScaleLink.Detail : STRING[120] = "127.0.0.1:4001, attempt 1, next in 1 s"
    ```

    Every 2 s the station tries again, and since nothing listens on the port, the computer refuses
    the connection. `Detail` counts the attempts and says when the next one comes.

    Ask the runtime what fails, step by step:

    ```text
    trust-runtime ctl --project . diagnose tcp:Station.Scale
    ```

    ```text
    list        ok        0 ms  allowed by "127.0.0.1:4001"
    route       ok        0 ms  127.0.0.1 from 127.0.0.1
    port        failed    0 ms  connection refused by 127.0.0.1:4001 (os error 111)
    connection  failed    0 ms  Failed · 127.0.0.1:4001, attempt 2, next in 1 s; connection refused by 127.0.0.1:4001 (os error 111); 1 connection, 4 failures, 742 B in, 162 B out
    Nothing listens on port 4001 of 127.0.0.1: the host refused the test connection in 0 ms.
    ```

    The diagnosis takes the address and port that the station tries. `runtime.toml` allows them,
    and this computer reaches the address. Then the diagnosis makes a test connection to the port,
    which it would close at once, and the computer refuses it. The station's own connection is not
    open: its line gives the link's state, its latest error and its counters. The last line names
    the cause, and the command ends with 1, since a step failed.

9. 10 s after the scale went away, the link's alarm comes:

    ```text
    trust-runtime ctl --project . read Station.ScaleLink.LinkFailed.Active Station.ScaleLink.Detail
    ```

    ```text
    scan=820 time_ns=82000101729 state=running quality=good
    Station.ScaleLink.LinkFailed.Active : BOOL = true
    Station.ScaleLink.Detail : STRING[120] = "127.0.0.1:4001, attempt 5, next in 1 s"
    ```

10. Switch the scale on again, and read a few seconds later:

    ```text
    trust-runtime ctl --project . io-write %IX0.0 false
    trust-runtime ctl --project . read Station.Scale.Connected Station.Weight Station.ScaleLink.Detail Station.ScaleLink.LinkFailed.Active
    ```

    ```text
    scan=880 time_ns=88000130682 state=running quality=good
    Station.Scale.Connected : BOOL = true
    Station.Weight : STRING[40] = "+0012.345 kg"
    Station.ScaleLink.Detail : STRING[120] = "127.0.0.1:4001, open 3 s, 28 B in, 9 B out"
    Station.ScaleLink.LinkFailed.Active : BOOL = false
    ```

    The station connected at its next attempt, by itself, and the alarm went with the fault.

11. Read the newest events:

    ```text
    trust-runtime ctl --project . events --limit 6
    ```

    ```text
    {"attempts":6,"down_ms":14001,"event":"connected","link":"tcp:Station.Scale","local":"127.0.0.1:55480","peer":"127.0.0.1:4001","time_ns":84300992697,"type":"socket"}
    {"event":"connected","link":"tcp_server:Simulator.Server","local":"127.0.0.1:4001","peer":"127.0.0.1:55480","time_ns":84300992697,"type":"socket"}
    {"event":"listening","link":"tcp_server:Simulator.Server","peer":"127.0.0.1, port 4001","time_ns":82400141022,"type":"socket"}
    {"attempts":1,"error":"Refused","event":"failed","link":"tcp:Station.Scale","peer":"127.0.0.1:4001","text":"connection refused by 127.0.0.1:4001 (os error 111)","time_ns":72300120391,"type":"socket"}
    {"bytes_in":751,"bytes_out":162,"error":"ClosedByPeer","event":"closed","link":"tcp:Station.Scale","local":"127.0.0.1:56230","open_ms":68100,"peer":"127.0.0.1:4001","text":"closed by 127.0.0.1:4001","time_ns":70300148451,"type":"socket"}
    {"bytes_in":162,"bytes_out":751,"error":"None","event":"closed","link":"tcp_server:Simulator.Server","local":"127.0.0.1:4001","open_ms":68000,"peer":"127.0.0.1:56230","time_ns":70200098229,"type":"socket"}
    ```

    From the oldest: the scale's server closed its client without an error, since the scale was
    switched off; the station's connection ended with `ClosedByPeer` after 68.1 s open, with the
    bytes each way; its first attempt after that was refused; the scale listened again; and the
    station connected, after 6 failed attempts and 14 s without the scale. The attempts between the
    first and the last are counted, not listed: a link records an event of a kind at once, and for
    a minute after it counts the further events of that kind. When the minute ends, it records the
    last of them with how many came, as `repeats`. So a device that is away all night leaves a few
    events, not thousands. And if you switched the scale off within a minute of the start, this
    step's `failed` and `connected` come only when the start's minute ends, with their `repeats`.

12. Stop the runtime:

    ```text
    trust-runtime ctl --project . shutdown --exit
    ```

## What happened

**The allow lists.** The program decides where it connects, with `Host` and `Port`, and
`runtime.toml` decides what it may reach: the runtime checks each attempt against
`[runtime.sockets]`. So whoever commissions the machine sees in one file every device that the
program talks to, and a program cannot reach a computer that the file leaves out.

**The request and the reply.** A rising edge of `Send`, as the block sees it when it is called,
sends `TxLength` bytes of `TxBuffer`. `Busy` stays TRUE until the runtime has handed them all to
the network, and then `Done` is TRUE for one scan. Since the runtime reads `TxBuffer` until then,
the simulated scale changes its `Tx` only after `Done` (`src/scale_simulator.st`). Before each scan,
the runtime puts the bytes that came since the last scan into `RxBuffer`, from its first element,
and their number into `Received`: 0 when none came.

**The stream.** TCP delivers the bytes in order, but without the borders of the messages. The
simulated scale sends its reading in two parts, the number and, 0.3 s later, the unit and the
line's end, as a scale behind a serial-to-Ethernet converter may. The station appends each byte to
`Line` and drops CR. Only at LF, the line's end, does it set `Weight` and count the reply. So
`Weight` is never half a reading, however the bytes come. Without the scale, the station empties
`Line` and `Weight`, so that nobody goes on with a weight the scale no longer gives.

**The faults.** `ErrorID` names the cause, so that a program can act on it, and `LastError` says
it in words with the address. Each cause has its first thing to check:

| `ErrorID` | What to check |
|---|---|
| `Refused` | nothing listens on that port of the host: whether the device's server is switched on, and whether the port is right |
| `NoAnswer` | whether the host is on and the address is right; a firewall that drops the connection |
| `ClosedByPeer` | the peer's own log: its limit of connections, a request it refused, an idle timeout |
| `NotAllowed` | the entry to add to `runtime.toml`, which the text names |

A text whose cause the operating system reported ends with that system's own code: `(os error 111)`
is Linux's code for a refused connection, and Windows and macOS give their own.

A scale that loses its power or its cable closes nothing. Then the probes of `KeepAlive`, 30 s by
default, find it, and the station reports `PeerSilent`. The block retries every `RetryTime` for as
long as `Enable` is TRUE, 5 s by default and 2 s here.

**The link.** Each socket block is a link, named by its kind and its instance path:
`tcp:Station.Scale`, and `tcp_server:Simulator.Server` for the scale's server. `ScaleLink`, a
`Comm.Link` with that name, gives the link's `State`, `LastError` and `Detail` to the program, and
raises its alarm when the link has been without its connection for `AlarmDelay`, here 10 s. Devices
& Connections in VS Code and the HMI's link faceplate show the same link. `ctl events` keeps its
history: when each connection opened and closed and why, with the failed attempts and the time
down.

## Try it yourself

- Leave the station's entry out: write `connect = []` in `runtime.toml` and start the runtime again.
  No build is needed, since the runtime reads `runtime.toml` when it starts. `validate` still
  answers `Project ok`, since the program gives `Host` and `Port` only when it runs. The station's
  first attempt is refused:

    ```text
    Station.Scale.ErrorID : Comm.SocketError = "NotAllowed"
    Station.Scale.LastError : STRING[120] = "not allowed: 127.0.0.1:4001 is not in [runtime.sockets] connect"
    ```

  `trust-runtime ctl --project . diagnose tcp:Station.Scale` names the entry to add. It finds no
  route and makes no test connection, since the list does not allow the address:

    ```text
    list        failed    0 ms  not allowed: 127.0.0.1:4001 is not in [runtime.sockets] connect
    connection  failed    0 ms  Failed · 127.0.0.1:4001, attempt 4, next in 1 s; not allowed: 127.0.0.1:4001 is not in [runtime.sockets] connect; 0 connections, 4 failures, 0 B in, 0 B out
    [runtime.sockets] connect does not allow 127.0.0.1:4001; add "127.0.0.1:4001" to it.
    ```

- Play the scale yourself, on Linux or macOS: switch the simulated scale off
  (`trust-runtime ctl --project . io-write %IX0.0 true`), and listen on its port with
  `nc -l 127.0.0.1 4001`. Within 2 s the station connects to `nc`, which prints the station's
  request, `W`, about once a second. Type `+0001.000 kg` and press Enter: `Station.Weight` reads
  `+0001.000 kg`. The station takes a line that ends with LF alone, as Enter sends it, since it
  drops CR. Stop `nc` with Ctrl+C, and the station reports `ClosedByPeer`.

## Reference

- Specification 49, TCP and UDP for Structured Text: what a program may reach (§3),
  `Comm.TcpClient` (§4), `Comm.TcpServer` (§5), the errors (§7), the events (§8) and the links
  (§9).
- The Comm library guide, its chapters *TCP Client* and *TCP Server*.
- `[runtime.sockets]` in the `runtime.toml` reference, and the `trust-runtime ctl` commands `read`,
  `io-write` and `events`, in the reference of the documentation.
