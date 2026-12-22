# EtherNet/IP

truST talks to Logix controllers, the Allen-Bradley ControlLogix and CompactLogix, over EtherNet/IP
as a client. It reads and writes the controller's tags by name, with explicit messages on TCP port
44818, in two ways:

- Cyclic points: `enip.toml` binds tags of the controller to global variables of the program, and
  the runtime exchanges them every `cycle_ms`. A quality variable says whether each value is
  current.
- The message block `Comm.EnipMessage`: the program reads or writes one tag when it asks to, as the
  `MSG` instruction of a Logix program does.

Both reach a tag the way the controller's own program names it, for example `Line_Speed`,
`Recipe[3].Temp` or `Program:MainProgram.Count`. Implicit I/O connections (produced and consumed
tags), Micro800 controllers and a route through more than one chassis are not supported.

## Quick Start: Cyclic Points

1. In the controller's project, note the address of the Ethernet module and the slot of the
   controller in its chassis (0 on a CompactLogix). A tag the runtime writes needs External Access
   Read/Write.

2. In **Devices & Connections**, open the runtime’s **Settings** and
   select **EtherNet/IP**. The resulting `enip.toml` looks like this.

    ```toml
    [[connections]]
    name = "line1"
    host = "192.168.1.10"
    slot = 0

    [[connections.points]]
    var = "line1_speed"
    tag = "Line1_Speed"
    access = "read"

    [[connections.points]]
    var = "line1_setpoint"
    tag = "Program:MainProgram.Setpoint"
    access = "write"
    ```

    Every key is in the [`enip.toml` reference](../../reference/config/enip-toml.md).

3. Declare the variables as globals of the type of the tags, and a quality variable for each point
    whose freshness the program needs:

    ```iecst
    VAR_GLOBAL
        line1_speed : DINT;
        line1_speed_quality : Comm.PointQuality;
        line1_setpoint : DINT;
    END_VAR
    ```

    The project's `trust-lsp.toml` names the `Comm` library, which holds `Comm.PointQuality`.

4. Switch the driver on in `runtime.toml`:

    ```toml
    [runtime.enip]
    enabled = true
    config_path = "enip.toml"
    ```

5. Build and start the runtime. The connection's link, `enip:line1`, shows in `Comm.Link` and in
    Devices & Connections. `trust-runtime ctl events` lists what the connection did.

At start the runtime checks that each variable exists and has a type that a tag can have, and
refuses the start otherwise, naming the point. It reads each tag once when the connection opens and
checks the controller's type against the variable's: a `DINT` tag does not bind to a `UDINT`
variable, since the value would change without a word. A point that fails has the quality `Error`
and a text that says why, and the connection goes on with the other points.

The runtime needs no entry in `[runtime.sockets]` for these connections: `enip.toml` is the list of
what it exchanges.

## Quality

`Comm.PointQuality` has three values:

| Value | Meaning |
| --- | --- |
| `Good` | the latest read succeeded within `timeout_ms` plus two cycles; for a point that is only written, the connection is open and the latest write did not fail |
| `Stale` | no value yet, the connection is down, or the value is older than that; the variable keeps its last value |
| `Error` | the point itself failed: its tag does not exist, its type does not match, or the program's value cannot be written |

A connection that fails closes, waits `retry_ms` and connects again by itself. A `REAL` or `LREAL`
that is not a finite number is never written to the controller.

## Quick Start: The Message Block

A program that reads the line speed once a second:

```iecst
USING Comm;

PROGRAM ReadSpeed
VAR
    Ask : EnipMessage;
    Tick : TON;
    Reply : ARRAY[0..3] OF BYTE;
    Raw : DWORD;
    Speed : DINT;
END_VAR
    Tick(IN := NOT Tick.Q, PT := T#1s);
    Ask(Execute := Tick.Q, Host := '192.168.1.10', Slot := 0, Tag := 'Line_Speed',
        Elements := 1, Data := Reply);
    IF Ask.Done THEN
        Raw := SHL(BYTE_TO_DWORD(Reply[3]), INT#24) OR SHL(BYTE_TO_DWORD(Reply[2]), INT#16)
            OR SHL(BYTE_TO_DWORD(Reply[1]), INT#8) OR BYTE_TO_DWORD(Reply[0]);
        Speed := DWORD_TO_DINT(Raw);
    END_IF;
END_PROGRAM
```

The runtime reaches only the hosts that `[runtime.sockets] connect` lists, so the block needs its
host there:

```toml
[runtime.sockets]
connect = ["192.168.1.10:44818"]
```

`Data` holds the controller's bytes: a `DINT` is four bytes, the least significant first. A write
sends the first `Elements` times the element's size bytes of `Data`. The
[Comm library guide](../../develop/libraries/comm.md#ethernetip-message) lists every input and
output of the block.

## When It Fails

`ErrorID` names the cause, `LastError` says what happened, and a link's latest error is the same
text. `Status` and `ExtStatus` carry the controller's own CIP status codes, which the controller's
documentation explains.

| `ErrorID` | What to check |
| --- | --- |
| `NotAllowed` | the entry to add to `[runtime.sockets] connect`, which `LastError` names |
| `CannotResolve` | the spelling of the name; the computer's DNS servers |
| `Refused` | whether the address is the controller's or its Ethernet module's, and port 44818 |
| `NoAnswer` | whether the controller is on and the address right; a firewall that drops the connection |
| `Unreachable` | the computer's network: the cable, the address and mask, the gateway |
| `ConnectionLost` | the module's limit of connections, a restarted module, a firewall's idle timeout |
| `NoReply` | the controller's load and the network's; a longer `Timeout` or `timeout_ms` |
| `SessionRefused` | whether the device speaks EtherNet/IP explicit messages; its limit of sessions |
| `RouteFailed` | the slot of the controller in the chassis, 0 on a CompactLogix; whether the host is the controller's Ethernet module |
| `TagNotFound` | the tag's name as the controller has it, a program's tag as `Program:<program>.<tag>`; its External Access, which must not be None |
| `TypeMismatch` | the type of the variable, which must be the tag's type |
| `OutOfRange` | `Elements`, or the array's size; the index in the tag's name |
| `AccessDenied` | the tag's External Access: Read/Write for a write; a constant or a safety tag is not written |
| `NoRoom` | the size of `Data`, or `Elements` |
| `BadTag` | the tag's name |
| `BadInput` | the block's inputs: an empty `Host`, an `Elements` of 0 |
| `CipError` | the status's meaning, which the text names |
| `BadReply` | whether the device at that address is a Logix controller or its module |
| `NoBuffer` | pass a variable that keeps its value between the scans as `Data` |
| `Other` | the operating system's reason, which the text gives |

## Events

The runtime records each connection's and each block's history as events of type `enip`, which
`trust-runtime ctl events` shows: `connected`, `failed`, `closed`, `point_failed` and
`point_recovered`. A link records an event of a kind at once. For a minute after it, the link
counts further events of that kind, then records the last of them with how many came as `repeats`
and waits twice as long, up to an hour, so a controller that is switched off, or a point that fails
and recovers all night, does not fill the history. The kinds count apart: `connected`, `failed` and
`closed` for the whole link, and `point_failed` and `point_recovered` for each point, by its
variable, so a second point that fails within the minute is recorded at once with its own name. A
stop, a restart or an online change records at once what a block's link counted, and when the
runtime shuts down the link of each connection does the same, with a `closed` for its session. For
example:

```json
{"type": "enip", "link": "enip:line1", "event": "failed", "peer": "192.168.1.10:44818",
 "slot": 3, "error": "RouteFailed",
 "text": "192.168.1.10 cannot reach slot 3: connection failure, link address not valid (16#01, 16#0312)",
 "attempts": 1}
```

## What The Driver Does Not Do

- A request and a reply carry at most 480 bytes each, the limit of an unconnected message. A longer
  tag is read and written in parts.
- The runtime reads and writes tags by name. Implicit I/O, a controller's whole structures and
  Micro800 controllers are later steps.

## Tested With

The driver was tested against truST's simulated Logix controller, `enip_simulator`, an example of
`trust-runtime` that the example project `examples/communication/ethernet_ip` runs against
(`cargo run -p trust-runtime --example enip_simulator`). The driver's tests use the same simulated
controller, which answers as a Logix controller does, its error replies included: an unknown tag, a
wrong type, an empty slot, a refused session, a reply that never comes and a closed connection. The
codec is checked frame by frame against the specification.

A test against a real ControlLogix or CompactLogix follows. It runs the same journeys on the
controller, the example project's reads and writes in both ways, cyclic points and the message
block, and the failures above, before a release claims them on hardware.

## Related

- [`enip.toml` reference](../../reference/config/enip-toml.md)
- [Comm library guide](../../develop/libraries/comm.md)
- [Protocol Matrix](../protocol-matrix.md)
