# S7: A Press Cell Talks to Its Siemens CPU

A press cell reads its press's pressure and strokes from a Siemens CPU, writes the setpoint and the
start to it, asks it for its whole data block once, loses the CPU and finds it again. You learn how
a program exchanges values with an S7-1200 or S7-1500 over S7 communication, with no add-on product,
and how the runtime tells you why a connection or a value failed.

## What you learn

- `s7.toml` names the CPU and the values to exchange. Each point is a global of the program, the
  address of the value in the CPU, its IEC type and whether the runtime reads or writes it. The
  runtime reads the read points before each scan and writes the write points after it, on a thread
  of the connection, so a scan never waits for the network.
- A global named like a point with `_quality` added, of the type `Comm.S7Quality`, tells whether the
  value is `Good`, `Stale` (no answer yet, or none lately) or `Error` (the CPU refused the point).
- `[runtime.sockets]` in `runtime.toml` names what the runtime may connect to. An address that is
  not listed fails with `NotAllowed`, and the error names the entry to add.
- A `Comm.S7Get` reads an address range once, when the program asks, and gives the bytes as the CPU
  holds them, most significant byte first. The program turns them into numbers. A `Comm.S7Put`
  writes a range the same way.
- When the CPU goes away, the points turn `Stale` and keep their last values, the link `s7:press1`
  fails, the runtime connects again by itself, and `trust-runtime ctl events` keeps the history.

## What you need

- `trust-runtime`, from the truST extension for VS Code or a release archive, and two terminals.
- Nothing else: the project simulates the CPU itself. A second program, `PressCpu`, plays an S7-1500
  with a `Comm.TcpServer` on this computer's loopback address, `127.0.0.1`, port 10102. A real CPU
  listens on port 102, which on Linux only a privileged process may take.
- About 25 minutes.

## Step by step

1. Open a terminal in `examples/communication/s7_press` and build the project:

    ```text
    trust-runtime build --project . --sources src
    ```

    It writes the program's image, here on an x86-64 Linux computer, and then names the image's
    memory figure and its sources:

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 100876 bytes: code 32201, read-only data 40, starting memory 3960
    Memory figure: 20139 bytes (areas 3961, stack 5930, bookkeeping 10240, retain capture 8)
    Sources: 6 file(s)
     - /path/to/s7_press/libraries/alarm/src/alarm.st
     - /path/to/s7_press/libraries/comm/src/comm.st
     - /path/to/s7_press/libraries/comm/src/s7.st
     - /path/to/s7_press/src/config.st
     - /path/to/s7_press/src/main.st
     - ... +1
    ```

    The sources are the three files of `src` and the two libraries that `trust-lsp.toml` names:
    `Comm`, whose blocks and types the programs use, and `Alarm`, which `Comm.Link` uses. Both are
    copied unchanged into `libraries/`, so that the example stands on its own.

2. Open `src/main.st`. Its globals are the press's values, as the CPU's data block 10 holds them:

    ```iecst
    VAR_GLOBAL
        press1_pressure : INT;
        press1_pressure_quality : S7Quality;
        press1_strokes : DINT;
        press1_moving : BOOL;
        press1_setpoint : INT;
        press1_start : BOOL;
    END_VAR
    ```

    The program `PressCell`, which `src/config.st` runs as `Cell`, never talks to the CPU. It sets
    the setpoint, 600 tenths of a bar, which is 60.0 bar, and starts the press when the operator's
    Go button, the input `%IX0.1`, is pressed and the CPU's pressure reading is good:

    ```iecst
    press1_setpoint := 600;
    press1_start := Go AND press1_pressure_quality = S7Quality#Good;
    ```

3. Open `s7.toml`. It names the CPU and binds each global to an address in its data block 10:

    ```toml
    [[connections]]
    name = "press1"
    host = "127.0.0.1"
    port = 10102
    rack = 0
    slot = 1
    cycle_ms = 100
    retry_ms = 1000

    [[connections.points]]
    var = "press1_pressure"
    address = "DB10.DBW0"
    type = "INT"

    [[connections.points]]
    var = "press1_setpoint"
    address = "DB10.DBW6"
    type = "INT"
    access = "write"
    ```

    `DB10.DBW0` is the word at byte 0 of data block 10. A point is read unless it says
    `access = "write"`. The file holds three more points, `press1_strokes` (`DB10.DBD2`, a `DINT`),
    `press1_moving` (`DB10.DBX8.1`, a `BOOL`) and the write point `press1_start` (`DB10.DBX8.0`).
    `rack` and `slot` tell the CPU which of its connections this is: a real S7-1200 or S7-1500 is
    rack 0, slot 1. The runtime reads the points every `cycle_ms`, and tries again every `retry_ms`
    after a failure.

4. Open `runtime.toml`. Two sections matter here:

    ```toml
    [runtime.sockets]
    connect = ["127.0.0.1:10102"]
    listen = ["127.0.0.1:10102"]

    [runtime.s7]
    enabled = true
    config_path = "s7.toml"
    ```

    The runtime connects only where `[runtime.sockets] connect` allows, so whoever commissions the
    machine sees every device in one file. The simulated CPU needs the `listen` entry for its own
    server, which nothing outside this computer can reach. `[runtime.s7]` switches the driver on and
    names its file. The resource's `cycle_interval_ms`, 20, is the interval of `CpuTask`, the
    simulated CPU's task. `src/config.st` runs the press cell in `CellTask`, which comes every fifth
    scan, each 100 ms. Check the configuration:

    ```text
    trust-runtime validate --project .
    ```

    ```text
    Project ok
    ```

5. Start the runtime, and leave it running:

    ```text
    trust-runtime run --project .
    ```

6. In the second terminal, read the press's values and its link:

    ```text
    trust-runtime ctl --project . read press1_pressure press1_pressure_quality press1_strokes press1_moving press1_setpoint press1_start Cell.PressLink.State Cell.PressLink.Detail
    ```

    ```text
    scan=73 time_ns=1460211291 state=running quality=good
    press1_pressure : INT = 0
    press1_pressure_quality : Comm.S7Quality = "Good"
    press1_strokes : DINT = 0
    press1_moving : BOOL = false
    press1_setpoint : INT = 600
    press1_start : BOOL = false
    Cell.PressLink.State : Comm.LinkState = "Connected"
    Cell.PressLink.Detail : STRING[120] = "127.0.0.1:10102, PDU 480, open 0 s, 143 B in, 219 B out"
    ```

    The press is at rest: pressure 0, no strokes. The pressure is `Good`: the CPU answered.
    `Cell.PressLink` is a `Comm.Link` named `s7:press1`, the link that the runtime makes of the
    connection, and its `Detail` gives the CPU's address, the PDU size that the CPU took, how long
    the connection has been open, and the bytes each way.

7. See how the connection began:

    ```text
    trust-runtime ctl --project . events
    ```

    Its answer is one line of JSON. Its events, the S7 ones of them, newest first, are here each on
    a line of its own:

    ```text
    {"attempts":1,"down_ms":1111,"event":"connected","link":"s7:press1","local":"127.0.0.1:33530","pdu":480,"peer":"127.0.0.1:10102","time_ns":1140138785,"type":"s7"}
    {"attempts":1,"error":"Refused","event":"failed","link":"s7:press1","peer":"127.0.0.1:10102","text":"connection refused by 127.0.0.1:10102 (os error 111)","time_ns":9112613,"type":"s7"}
    ```

    The first attempt came 9 ms into the run, before the simulated CPU, a program of this runtime,
    had opened its port, so it was refused: `failed`, with the cause `Refused` and the operating
    system's words. A second later, after `retry_ms`, the runtime tried again and connected:
    `connected` names this runtime's address and port, `local`, the CPU's, `peer`, and the PDU size
    that the CPU took, 480 bytes. It also gives the failed attempts that came before, `attempts`,
    and how long the link was down, `down_ms`, here 1111 ms. Had the port been open already, the
    connection would have come at once, and `connected` would stand alone.

8. Press the Go button, the input `%IX0.1`, and read the press:

    ```text
    trust-runtime ctl --project . io-write %IX0.1 true
    trust-runtime ctl --project . read press1_pressure press1_moving press1_start Cpu.Pressure Cpu.Setpoint
    ```

    ```text
    scan=90 time_ns=1800224867 state=running quality=good
    press1_pressure : INT = 15
    press1_moving : BOOL = true
    press1_start : BOOL = true
    Cpu.Pressure : DINT = 40
    Cpu.Setpoint : DINT = 600
    ```

    `io-write` answers that the runtime has queued the write for its next scan. The runtime wrote
    the start to the CPU after the scan, and the setpoint with it, the first time it was connected.
    The simulated CPU moves its pressure toward the setpoint, 0.5 bar in each scan of its task,
    which comes every 20 ms, and the runtime reads the pressure back every 100 ms. So
    `press1_pressure`, which the CPU held up to 100 ms ago, is a little behind `Cpu.Pressure`, the
    CPU program's own variable, and your numbers will differ from these, since the press moves while
    you read. Read again a few seconds later:

    ```text
    trust-runtime ctl --project . read press1_pressure press1_strokes press1_moving Cpu.Strokes
    ```

    ```text
    scan=210 time_ns=4200268791 state=running quality=good
    press1_pressure : INT = 600
    press1_strokes : DINT = 1
    press1_moving : BOOL = false
    Cpu.Strokes : DINT = 1
    ```

    The pressure reached 600, so the press made a stroke and the CPU counted it.

9. Ask the CPU for its whole data block once. The operator's Read all button is the input `%IX0.2`,
   and a `Comm.S7Get` reads the 12 bytes of data block 10 when the button goes up:

    ```text
    trust-runtime ctl --project . io-write %IX0.2 true
    trust-runtime ctl --project . read Cell.Snapshot.Busy Cell.Snapshot.Received Cell.BlockPressure Cell.BlockStrokes Cell.Snapshots Cell.SnapshotError
    ```

    ```text
    scan=237 time_ns=4741848247 state=running quality=good
    Cell.Snapshot.Busy : BOOL = false
    Cell.Snapshot.Received : UDINT = 12
    Cell.BlockPressure : INT = 600
    Cell.BlockStrokes : DINT = 1
    Cell.Snapshots : UDINT = 1
    Cell.SnapshotError : Comm.S7Error = "None"
    ```

    `Busy` is FALSE again and `Received` is 12, the bytes of the whole data block. The program
    turned them into the numbers `BlockPressure`, 600, and `BlockStrokes`, 1, which are the values
    of step 8, and counted the answer in `Snapshots`. `SnapshotError` is `None`. `Done`, which
    `PressCell` reads, was TRUE for one scan only, and that is why this read does not show it: the
    program keeps its numbers and its count.

10. Switch the CPU off with the input `%IX0.0`, and read at once what the press cell knows:

    ```text
    trust-runtime ctl --project . io-write %IX0.0 true
    trust-runtime ctl --project . read press1_pressure_quality press1_pressure Cell.PressLink.State Cell.PressLink.LastError
    ```

    ```text
    scan=253 time_ns=5060198537 state=running quality=good
    press1_pressure_quality : Comm.S7Quality = "Stale"
    press1_pressure : INT = 600
    Cell.PressLink.State : Comm.LinkState = "Failed"
    Cell.PressLink.LastError : STRING[120] = "closed by 127.0.0.1:10102"
    ```

    The CPU closed the connection. The pressure is `Stale`, which tells the program that the value
    is old, and the global keeps its last value, so that nothing jumps to zero. Read the link again
    a few seconds later:

    ```text
    trust-runtime ctl --project . read Cell.PressLink.State Cell.PressLink.Detail
    ```

    ```text
    scan=447 time_ns=8940093198 state=running quality=good
    Cell.PressLink.State : Comm.LinkState = "Failed"
    Cell.PressLink.Detail : STRING[120] = "127.0.0.1:10102, attempt 4, next in 1 s"
    ```

    The runtime tries again every `retry_ms`, here each second. The `Detail` counts the attempts
    since the connection was lost and tells when the next one comes. The link raises its alarm when
    it has been without the CPU for `AlarmDelay`, 10 s.

11. Press Read all while the CPU is off. Lower the input first, so that the button goes up again:

    ```text
    trust-runtime ctl --project . io-write %IX0.2 false
    trust-runtime ctl --project . io-write %IX0.2 true
    trust-runtime ctl --project . read Cell.Snapshot.Busy Cell.SnapshotError Cell.Snapshot.LastError Cell.Snapshots
    ```

    ```text
    scan=294 time_ns=5880082121 state=running quality=good
    Cell.Snapshot.Busy : BOOL = false
    Cell.SnapshotError : Comm.S7Error = "NotConnected"
    Cell.Snapshot.LastError : STRING[120] = "not connected to press1: closed by 127.0.0.1:10102"
    Cell.Snapshots : UDINT = 1
    ```

    The request ended at once: the connection is down, so the runtime did not wait for it to come
    back. `SnapshotError` is `NotConnected`, and `LastError` says why, with the connection's latest
    error: `closed by 127.0.0.1:10102`. `Snapshots` stays 1, since no answer came. `Error`, like
    `Done`, is TRUE for one scan only, and that is why the program copies the cause into
    `SnapshotError`.

12. Switch the CPU on again, and read a few seconds later:

    ```text
    trust-runtime ctl --project . io-write %IX0.2 false
    trust-runtime ctl --project . io-write %IX0.0 false
    trust-runtime ctl --project . read press1_pressure_quality press1_pressure press1_strokes Cell.PressLink.State Cell.PressLink.Detail Cpu.Setpoint Cpu.Strokes
    ```

    ```text
    scan=563 time_ns=11260589272 state=running quality=good
    press1_pressure_quality : Comm.S7Quality = "Good"
    press1_pressure : INT = 240
    press1_strokes : DINT = 0
    Cell.PressLink.State : Comm.LinkState = "Connected"
    Cell.PressLink.Detail : STRING[120] = "127.0.0.1:10102, PDU 480, open 1 s, 525 B in, 750 B out"
    Cpu.Setpoint : DINT = 600
    Cpu.Strokes : DINT = 0
    ```

    The CPU is back, and the runtime connected to it by itself, at its next attempt. The points are
    `Good` again and the link reads `Connected`. The CPU lost its values when it was off:
    `Cpu.Strokes` is 0 again. It holds the setpoint 600 and the start, since the runtime wrote them
    after it had connected, and the Go button is still pressed, so the press has begun a new stroke,
    and the pressure is on its way up. The bytes in `Detail` are those of the new connection.

13. Read the newest events, here the S7 ones of them:

    ```text
    trust-runtime ctl --project . events --limit 6
    ```

    ```text
    {"address":"DB10.DBB0","block":"Cell.Snapshot","error":"NotConnected","event":"request_failed","link":"s7:press1","peer":"127.0.0.1:10102","text":"not connected to press1: closed by 127.0.0.1:10102","time_ns":5747181743,"type":"s7"}
    {"bytes_in":1522,"bytes_out":2156,"error":"ClosedByPeer","event":"closed","link":"s7:press1","local":"127.0.0.1:33530","open_ms":3703,"peer":"127.0.0.1:10102","text":"closed by 127.0.0.1:10102","time_ns":4840103543,"type":"s7"}
    {"attempts":1,"down_ms":1111,"event":"connected","link":"s7:press1","local":"127.0.0.1:33530","pdu":480,"peer":"127.0.0.1:10102","time_ns":1140138785,"type":"s7"}
    ```

    These are the newest S7 events among the runtime's own, newest first. `request_failed` is the
    Read all of step 11: the block's path, `Cell.Snapshot`, its address, the cause `NotConnected`
    and the words. `closed` is the end of the connection when the CPU went away: its cause,
    `ClosedByPeer`, how long it was open, `open_ms`, and the bytes each way. `connected` is the
    first connection, which step 7 showed. The connection of step 12 is not here yet, and neither
    are the attempts that failed while the CPU was off: a link records the first event of a kind at
    once and counts the later ones for a minute.

14. Wait a minute, and read them again:

    ```text
    trust-runtime ctl --project . events --limit 6
    ```

    ```text
    {"attempts":4,"down_ms":5101,"event":"connected","link":"s7:press1","local":"127.0.0.1:46838","pdu":480,"peer":"127.0.0.1:10102","repeats":1,"time_ns":61120223720,"type":"s7"}
    {"attempts":1,"error":"Refused","event":"failed","link":"s7:press1","peer":"127.0.0.1:10102","repeats":1,"text":"connection refused by 127.0.0.1:10102 (os error 111)","time_ns":60020120770,"type":"s7"}
    {"address":"DB10.DBB0","block":"Cell.Snapshot","error":"NotConnected","event":"request_failed","link":"s7:press1","peer":"127.0.0.1:10102","text":"not connected to press1: closed by 127.0.0.1:10102","time_ns":5747181743,"type":"s7"}
    {"bytes_in":1522,"bytes_out":2156,"error":"ClosedByPeer","event":"closed","link":"s7:press1","local":"127.0.0.1:33530","open_ms":3703,"peer":"127.0.0.1:10102","text":"closed by 127.0.0.1:10102","time_ns":4840103543,"type":"s7"}
    ```

    The minute is over, and the link has recorded what it counted, with `repeats`, how many events
    of the kind it counted. `connected` is the connection of step 12, with `attempts`, 4, the
    attempts that failed before it, and `down_ms`, how long the link was down. `failed` is the first
    attempt that was refused after the CPU went away: the attempts after it, with the same cause,
    are only counted, in the `attempts` of the `connected` that follows. So a CPU that is away all
    night leaves a few events of a kind and their counts, not thousands.

15. Stop the runtime:

    ```text
    trust-runtime ctl --project . shutdown --exit
    ```

## What happened

**The points.** Before each scan the runtime puts the value of each read point that is `Good` into
its global. After the scan it hands each write point whose global changed to the connection's
thread, which writes it before its next read. A point that is not `Good` leaves its global as it is,
so the program keeps the last good value. After each new connection the runtime writes every write
point once, since a CPU that was off has lost what it held: that is why the setpoint and the start
reached the CPU again in step 12. The network work runs on a thread of the connection, never in the
scan.

**The quality.** A global named like the point with `_quality` added tells the program how far to
trust the value. `Stale` is the state before the first answer, while the connection is down, and for
a read point whose last good answer is older than `cycle_ms` plus `timeout_ms`. `Error` means the
CPU answered and refused that point, and the other points still work.

**The bytes of a block.** S7 keeps numbers with the most significant byte first, so the INT at
`DB10.DBW0` is `Block[0] * 256 + Block[1]`: the pressure 600 is `16#0258`, the bytes 2 and 88.
`PressCell` turns the bytes into numbers with the standard functions, `SHL`, `BYTE_TO_WORD` and
`WORD_TO_INT`. A rising edge of `Req` starts a request while `Busy` is FALSE. The runtime runs it
between the scans and answers before the first scan after it ended: `Busy` is FALSE and `Done` is
TRUE with the bytes in `Data` and their number in `Received`, or `Error` is TRUE with the cause in
`ErrorID` and the words in `LastError`. `Done` and `Error` stay TRUE until the program has called
the block once with them, so a program that calls it only now and then does not miss the answer, and
that is why the program keeps the numbers in `BlockPressure` and `BlockStrokes` and counts the
answers in `Snapshots`. A `Comm.S7Put` writes the first `Length` bytes of its `Data` the same way.

**The faults.** `ErrorID` names the cause, so that a program can act on it, and `LastError` says it
in words with the address. Each cause has its first thing to check:

| `ErrorID` | What to check |
|---|---|
| `NotAllowed` | the entry to add to `runtime.toml`, which the text names |
| `Refused` | nothing listens on port 102 of that host: the address, the CPU's Ethernet interface |
| `NoAnswer` | whether the CPU is on and the address right; a firewall |
| `ClosedByPeer` | the CPU closed the connection: it restarted, or it had no free connection |
| `ConnectionRejected` | the rack and slot; whether the CPU has a free connection |
| `NotPermitted` | PUT/GET permission on an S7-1200 or S7-1500 |
| `AddressOutOfRange` | the length of the data block; optimized block access on an S7-1200 or S7-1500 |
| `NoSuchObject` | whether the CPU has the data block |
| `NotConnected` | a block's request while the connection was down: the link `s7:press1` and its latest error |

The page "Siemens S7" in the documentation lists all 25 causes, `Comm.S7Error`, and the settings
that a real S7-1200 or S7-1500 needs before it answers.

**The link.** Each connection is a link, named `s7:` and the connection's name. `PressLink`, a
`Comm.Link` with that name, gives the link's `State`, `LastError` and `Detail` to the program, and
raises its alarm when the link has been without its CPU for `AlarmDelay`, here 10 s. `ctl events`
keeps its history: when each connection opened and closed and why, the failed attempts, the points
the CPU refused and the requests of the blocks that failed. A link records an event of a kind at
once, and for a minute after it counts the further events of that kind. When the minute ends, it
records the last of them with how many came, as `repeats`. So a CPU that is away all night leaves a
few events of a kind, not thousands.

## Try it yourself

- Leave the CPU's entry out: write `connect = []` in `runtime.toml` and start the runtime again. No
  build is needed, since the runtime reads `runtime.toml` when it starts. The runtime refuses to
  connect to an address that the list does not hold, before it opens a socket, and the link's latest
  error names the entry to add:

    ```text
    scan=12 time_ns=240301178 state=running quality=good
    Cell.PressLink.State : Comm.LinkState = "Failed"
    Cell.PressLink.LastError : STRING[120] = "not allowed: 127.0.0.1:10102 is not in [runtime.sockets] connect"
    press1_pressure_quality : Comm.S7Quality = "Stale"
    ```

- Point the pressure at an address past the end of the data block: write `address = "DB10.DBW30"`
  for `press1_pressure` in `s7.toml`, and start the runtime again. The simulated CPU's data block is
  12 bytes long, so it refuses that point, as a CPU refuses an address beyond its data block, and
  the other points are answered. The point's quality is `Error`, the link reads `Degraded`, and the
  event store records a `point_failed` event that names the point, its address and the cause:

    ```text
    scan=71 time_ns=1420228635 state=running quality=good
    press1_pressure : INT = 0
    press1_pressure_quality : Comm.S7Quality = "Error"
    press1_strokes : DINT = 0
    Cell.PressLink.State : Comm.LinkState = "Degraded"
    Cell.PressLink.LastError : STRING[120] = "DB10.DBW30 (press1_pressure): address out of range (item error 0x05)"
    {"address":"DB10.DBW30","error":"AddressOutOfRange","event":"point_failed","link":"s7:press1","peer":"127.0.0.1:10102","point":"press1_pressure","text":"DB10.DBW30 (press1_pressure): address out of range (item error 0x05)","time_ns":1260093323,"type":"s7"}
    {"attempts":1,"down_ms":1112,"event":"connected","link":"s7:press1","local":"127.0.0.1:57384","pdu":480,"peer":"127.0.0.1:10102","time_ns":1140097954,"type":"s7"}
    ```

- Ask a block for more than it can hold, or for a data block that the CPU does not have. In
  `src/main.st`, write `Length := 13` for the `Snapshot`, build and start the runtime, and press
  Read all (`%IX0.2`): the request ends at once, before the CPU is asked.

    ```text
    scan=83 time_ns=1660193144 state=running quality=good
    Cell.SnapshotError : Comm.S7Error = "BadLength"
    Cell.Snapshot.LastError : STRING[120] = "Length 13 exceeds Data (12 bytes)"
    Cell.PressLink.State : Comm.LinkState = "Connected"
    ```

    Write `Length := 12` again and `Address := 'DB11.DBB0'`: the CPU is asked, and answers that it
    has no such data block. The link stays connected, since a block's error is the block's own, and
    the event store records it:

    ```text
    scan=96 time_ns=1920401602 state=running quality=good
    Cell.SnapshotError : Comm.S7Error = "NoSuchObject"
    Cell.Snapshot.LastError : STRING[120] = "DB11.DBB0: object does not exist (item error 0x0A)"
    Cell.PressLink.State : Comm.LinkState = "Connected"
    {"address":"DB11.DBB0","block":"Cell.Snapshot","error":"NoSuchObject","event":"request_failed","link":"s7:press1","peer":"127.0.0.1:10102","text":"DB11.DBB0: object does not exist (item error 0x0A)","time_ns":1621476221,"type":"s7"}
    {"attempts":1,"down_ms":1103,"event":"connected","link":"s7:press1","local":"127.0.0.1:53986","pdu":480,"peer":"127.0.0.1:10102","time_ns":1140214240,"type":"s7"}
    ```

- Talk to a real CPU: in `s7.toml`, give the connection its `host`, leave out `port` for the default
  102, set `rack` and `slot` (0 and 1 for an S7-1200 or S7-1500), name your own points, and write
  the CPU's address, with port 102, in `[runtime.sockets] connect`. Take `PressCpu` out of
  `src/config.st`. On an S7-1200 or S7-1500, allow PUT/GET communication in the CPU's protection
  settings and switch off "Optimized block access" for each data block that you name: the page
  "Siemens S7" in the documentation has the whole list.

## Reference

- Specification 51, Siemens S7 communication: what a program may reach (§3), `s7.toml` (§4), the
  exchange of the points (§5), `Comm.S7Get` and `Comm.S7Put` (§6), the errors (§7), the events (§8)
  and the links (§9).
- The page "Siemens S7" under External Systems in the documentation, and the Comm library guide, its
  chapters *S7 Types* and *S7 Blocks*.
- `[runtime.sockets]` and `[runtime.s7]` in the `runtime.toml` reference, and the
  `trust-runtime ctl` commands `read`, `io-write` and `events`, in the reference of the
  documentation.
