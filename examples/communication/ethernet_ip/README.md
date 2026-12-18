# EtherNet/IP: A Line Station Reads and Sets Its Controller's Tags

A line station reads the speed that a Logix controller measures, tells the controller the speed to
run at, and asks it for its batch count with a message. You learn how a program reaches the tags of
a ControlLogix or CompactLogix controller, and how the runtime tells you whether a value is current.

## What you learn

- `enip.toml` binds the tags of a controller to global variables of the program. A `read` point
  copies the tag into the global every `cycle_ms`, and a `write` point copies the global into the
  tag.
- A global named like the point with `_quality` added, of type `Comm.PointQuality`, says whether the
  value is `Good`, `Stale` or in `Error`, so that the program does not go on with a value that the
  controller no longer gives.
- `Comm.EnipMessage` reads or writes one tag when the program asks, as the `MSG` instruction of a
  Logix program does. The host it reaches must be in `[runtime.sockets] connect`.
- When the controller goes away or a tag is wrong, the runtime names the cause, and
  `trust-runtime ctl events` keeps the history.

## What you need

- `trust-runtime`, from the truST extension for VS Code or a release archive, and two terminals.
- A Logix controller with three `DINT` tags, `Line1_Speed`, `Line1_Setpoint` and `Batch_Count`, whose
  Ethernet module is at the address in `enip.toml`. The tag `Line1_Setpoint` needs External Access
  Read/Write.
- Without a controller, a simulated one on this computer: in a checkout of the truST repository,
  `cargo run -p trust-runtime --example enip_simulator` serves the three tags on `127.0.0.1`, port
  44818. The steps below use it.
- About 20 minutes.

## Step by step

1. In the first terminal, start the simulated controller and leave it running:

    ```text
    cargo run -p trust-runtime --example enip_simulator
    ```

    It names the address it listens on and its tags. `Line1_Speed` wanders around 1,200,
    `Batch_Count` grows every 5 seconds, and `Line1_Setpoint` starts at 100.

2. In the second terminal, open a terminal in `examples/communication/ethernet_ip` and build the
    project:

    ```text
    trust-runtime build --project . --sources src
    ```

    The sources are the two files of `src` and the two libraries that `trust-lsp.toml` names:
    `Comm`, whose blocks and types the program uses, and `Alarm`, which `Comm.Link` uses. Both are
    copied unchanged into `libraries/`, so that the example stands on its own.

3. Open `enip.toml`. It lists one connection, to the controller, and two points:

    ```toml
    [[connections]]
    name = "line1"
    host = "127.0.0.1"
    port = 44818
    slot = 0
    cycle_ms = 100

    [[connections.points]]
    var = "line1_speed"
    tag = "Line1_Speed"
    access = "read"

    [[connections.points]]
    var = "line1_setpoint"
    tag = "Line1_Setpoint"
    access = "write"
    ```

    `slot` is the controller's place in its chassis: 0 on a CompactLogix, and the slot of the CPU
    in a ControlLogix chassis, reached through the Ethernet module at `host`. The runtime
    exchanges the two points every 100 ms.

4. Open `src/main.st`. The first block declares the two globals that the points bind, and the
    quality of the first:

    ```iecst
    VAR_GLOBAL
        line1_speed : DINT;
        line1_speed_quality : PointQuality;
        line1_setpoint : DINT;
    END_VAR
    ```

    The type of a global must be the type of its tag: a `DINT` tag binds to a `DINT` global. The
    program `LineStation` copies its input `Request`, which `config.st` places at `%IW0`, into
    `line1_setpoint` every scan, and shows the speed only while its quality is `Good`:

    ```iecst
    Current := line1_speed_quality = PointQuality#Good;
    IF Current THEN
        Speed := line1_speed;
    ELSE
        Speed := 0;
    END_IF;
    ```

    The runtime gives the controller the value of `line1_setpoint` once after it connects, and
    again each time the value changes.

5. Open `runtime.toml`. Its section `[runtime.enip]` switches the driver on, and `[runtime.sockets]`
    lists what the message block may reach:

    ```toml
    [runtime.enip]
    enabled = true
    config_path = "enip.toml"

    [runtime.sockets]
    connect = ["127.0.0.1:44818"]
    ```

    The cyclic points need no entry in `[runtime.sockets]`: `enip.toml` is the list of what the
    runtime exchanges. Check the configuration:

    ```text
    trust-runtime validate --project .
    ```

    It answers `Project ok`.

6. Start the runtime, and leave it running:

    ```text
    trust-runtime run --project .
    ```

7. In a third terminal, in the same folder, read what the station knows:

    ```text
    trust-runtime ctl --project . read line1_speed line1_speed_quality Station.Speed Station.Batches
    ```

    Each variable is printed with its path and its type. The speed is a number around 1,200, its
    quality is `Good`, `Station.Speed` is the same number, and `Station.Batches`, which the message
    block read, is 42 or more.

8. Tell the controller the speed to run at. When the runtime connected, it wrote the program's
    value, 0, into `Line1_Setpoint`, and the first terminal printed `Line1_Setpoint is now 0.` Set
    the input `Request`:

    ```text
    trust-runtime ctl --project . io-write %IW0 750
    ```

    The first terminal prints `Line1_Setpoint is now 750.` within a second: the runtime writes a
    `write` point when its global changes.

9. See how the connection began:

    ```text
    trust-runtime ctl --project . events
    ```

    Its answer is one line of JSON, with an event of type `enip` for each connection and block. The
    link `enip:line1` has the event `connected`, and the link `enip_msg:Station.Ask` the same, with
    the controller's address, `127.0.0.1:44818`, its slot and the session's handle.

10. Stop the simulated controller with Ctrl+C in the first terminal, and read again:

    ```text
    trust-runtime ctl --project . read line1_speed_quality Station.Speed Station.Ask.ErrorID
    ```

    Within the reply time, 1 s, the quality is `Stale`, `Station.Speed` is 0, and the message
    block's `ErrorID` is `Refused` or `ConnectionLost`. The runtime tries the connection again
    every 5 s. Start the simulated controller again, and within 5 s the quality is `Good` again.

## What happened

**The points.** The runtime started one worker for the connection `line1`, beside the scan, so
that a scan never waits for the network. The worker opened a TCP connection to port 44818,
registered an EtherNet/IP session and read each point's tag once to learn its type. It then
exchanged the points every `cycle_ms`: it wrote what waited to be written, and read `Line1_Speed`.
After each scan's inputs, the runtime put the latest value into `line1_speed` and its quality into
`line1_speed_quality`.

**The quality.** `Good` means the latest read succeeded within the reply time plus two cycles.
`Stale` means there is no value yet or the connection is down: the global keeps its last value, so
a program that cares looks at the quality, as `LineStation` does. `Error` means that the point
itself failed, for example because its tag does not exist or its type does not match its global's.
The connection goes on with the other points.

**The write.** A `write` point is written when its global changed since the runtime last took it,
and once after each connection, so that the controller has the program's value. That is why
`Line1_Setpoint` was 0 before you changed it, and not the 100 it started with.

**The message.** `AskTimer` gives `Ask` a rising edge of `Execute` once a second. The block keeps
its own session, so only the first message connects. A message reads the tag `Batch_Count` into
`Reply`, four bytes, and `Done` is TRUE for one scan. The bytes are the controller's own: a `DINT`
is four bytes, the least significant first, so the program joins them back with `SHL` and `OR`.

**The faults.** `ErrorID` names the cause, so that a program can act on it, and `LastError` says it
in words with the address. Each cause has its first thing to check:

| `ErrorID` | What to check |
|---|---|
| `Refused` | nothing listens on that port: whether the address is the controller's Ethernet module, and port 44818 |
| `NoAnswer` | whether the controller is on and the address right; a firewall that drops the connection |
| `RouteFailed` | `slot`, the controller's place in its chassis, 0 on a CompactLogix |
| `TagNotFound` | the tag's name as the controller has it; its External Access, which must not be None |
| `TypeMismatch` | the type of the global, which must be the tag's type |
| `NotAllowed` | the entry to add to `[runtime.sockets] connect`, which the text names |

**The links.** The connection is a link named `enip:line1`, and the message block one named
`enip_msg:Station.Ask`. A `Comm.Link` with that name gives the link's `State`, `LastError` and
`Detail` to the program, and Devices & Connections in VS Code and the HMI's link faceplate show
the same links. `ctl events` keeps their history.

## Try it yourself

- Leave the block's host out: write `connect = []` in `runtime.toml` and start the runtime again.
  No build is needed. The cyclic points still work, since `enip.toml` is their list, and the
  message block fails with `NotAllowed`:

    ```text
    Station.Ask.ErrorID : Comm.EnipError = "NotAllowed"
    ```

- Break a tag: change `Line1_Speed` to `Line1_Speeed` in `enip.toml` and start the runtime again.
  The quality of `line1_speed` is `Error`, the link `enip:line1` is `Degraded`, and its detail
  names the variable: `1 in error: line1_speed`. The connection goes on with the other point.

- Change the slot: write `slot = 3` in `enip.toml`. The simulated controller answers as an empty
  slot does, and the connection fails with `RouteFailed`, which names the slot.

## Reference

- Specification 50, EtherNet/IP for Logix controllers: the protocol (§2), what may be reached (§3),
  tag names and types (§4), the cyclic exchange (§5), `Comm.EnipMessage` (§6), the errors (§7),
  the events (§8) and the links (§9).
- The `enip.toml` reference and the EtherNet/IP page of the connections section of the
  documentation.
