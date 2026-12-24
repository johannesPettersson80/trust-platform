# 50 — EtherNet/IP

Status: decided with the owner on 11 and 12 December 2026.
- **The driver:** truST talks EtherNet/IP to Logix controllers natively, "like the ADS client: yes,
  we need those now, important for other users also" (11 December 2026).
- **Both ways of working:** the cyclic exchange of configured points, as the ADS client does, and
  an on-demand message block, as Rockwell's MSG instruction (12 December 2026).
- **Fault tracing:** it works as the big PLC brands' drivers do and is easier to trace than on
  CODESYS, TwinCAT or a Siemens controller: named causes with what to check, events, kept traffic
  and a step-by-step diagnosis, as specification 49 §7 and §8 do for the socket blocks (§8).

The details follow PLC practice, decided under the owner's delegation of 25 October 2026 ("do
whats professional, compare to twincat and codesys"), for the owner to review with this
specification:
- the keys of `enip.toml` and their defaults (§5), and the members of the message block (§6);
- the type rules: a point's type comes from the program's variable and is checked against the
  controller's reply; a signed and an unsigned type never match (§4);
- the causes and their texts (§7);
- a block's session stays open for 60 s after its last message (§6 item 6);
- a recording keeps what the driver wrote into the program as it keeps the socket blocks' writes
  (§10);
- the message block's host is checked against `[runtime.sockets] connect`; the cyclic
  connections are not, since `enip.toml` is itself the engineer's list (§3).

They are built in this order, each step its own pull request with its part of the guide and its
tests (§12):
1. the protocol crate (§2), the cyclic exchange (§5), the message block (§6), the causes (§7) and
   the events (§8 item 2);
2. the traffic and its pcapng file (§8 item 3);
3. the diagnosis (§8 item 4);
4. the chips (§11), whose deployment-record section is specified first.

## 1. Purpose

Many plants run Rockwell Logix controllers (ControlLogix, CompactLogix, GuardLogix). A truST
runtime beside one reads and writes its tags by name, with nothing to install on the controller:
- **cyclic points:** `enip.toml` binds globals of the program to tags; the runtime reads and
  writes them in the background, and the program sees their values and their quality at each
  scan, as with the ADS client (specification 11);
- **messages:** the program reads or writes a tag when it decides to, with `Comm.EnipMessage`, as
  a Logix program does with MSG.

Only explicit messaging is in scope: the controller answers requests, and nothing is configured
in it. Implicit (I/O) connections and produced and consumed tags are later steps (§13).

## 2. The protocol

The protocol is one implementation, the crate `trust-enip`: pure Rust, `#![forbid(unsafe_code)]`,
no heap and no dependency, so that a chip builds it as a computer does. It builds every request
into a buffer the caller gives and reads every reply from one, and it decodes requests and builds
replies too, which the tests' simulated controller uses. Each layout below is byte-exact, every
number little-endian, as the sources cite. Its tests check each frame against bytes worked out by
hand from these layouts.

Sources: the ODVA CIP Networks Library, Volume 1 "Common Industrial Protocol" and Volume 2
"EtherNet/IP Adaptation of CIP"; Rockwell Automation publication 1756-PM020, "Logix 5000
Controllers Data Access", for the Logix tag services.

1. **Encapsulation** (Volume 2, chapter 2, "Encapsulation Protocol", §2-3 "Encapsulation
   Message"). The runtime connects over TCP to port 44818, or the port configured. Every message
   starts with a 24-byte header: command (UINT), length of the data after the header (UINT),
   session handle (UDINT), status (UDINT), sender context (8 bytes, which the reply echoes) and
   options (UDINT, 0). A reply whose status is not 0 is refused with that status's name (§7):
   `0x0001` invalid or unsupported command, `0x0002` insufficient memory, `0x0003` poorly formed
   or incorrect data, `0x0064` invalid session handle, `0x0065` invalid length, `0x0069`
   unsupported protocol revision.
2. **The commands used** (Volume 2, §2-4 "Command Descriptions"):
   - `RegisterSession` (`0x0065`, §2-4.4): data protocol version 1 (UINT) and options 0 (UINT);
     the reply carries the session handle, which every later message carries.
   - `UnRegisterSession` (`0x0066`, §2-4.5): no data and no reply; the runtime then closes the
     connection.
   - `SendRRData` (`0x006F`, §2-4.7): interface handle 0 (UDINT), timeout 0 (UINT), and a common
     packet format with two items: the null address item (`0x0000`, length 0) and the
     unconnected data item (`0x00B2`), which holds the CIP request; the reply holds the CIP reply
     in the same item (Volume 2, §2-6 "Common Packet Format").
   - `ListIdentity` (`0x0063`, §2-4.2), which the diagnosis sends (§8 item 4): no session; the
     reply's CIP identity item (`0x000C`) gives the device's vendor, type, product code,
     revision, status, serial number and product name.
3. **The CIP request and reply** (Volume 1, chapter 2, "Messaging Protocol", the Message Router
   request and response formats). A request is the service (USINT), the path's size in 16-bit
   words (USINT), the path and the request data. A reply is the service with bit 7 set, a
   reserved byte, the general status (USINT), the size of the extended status in words (USINT),
   the extended status and the reply data. The general status names come from Volume 1, Appendix
   B "Status Codes" (§7).
4. **Unconnected Send** (Volume 1, chapter 3, the Connection Manager's `Unconnected_Send`
   service, `0x52`, to class `0x06` instance 1, path `20 06 24 01`). The runtime sends every tag
   request through it, so that the request reaches the controller in its slot behind the
   chassis's Ethernet module: priority and tick time `0x0A`, time-out ticks `0x05` (about 5 s at
   the controller), the embedded request's size (UINT), the embedded request, a pad byte when
   that size is odd, the route path's size in words (USINT), a reserved byte, and the route path,
   a port segment `01 <slot>`: the backplane, port 1, and the slot (Volume 1, Appendix C,
   §C-1.4.1 "Port Segment"). A CompactLogix answers for slot 0. A reply that the routing module
   gives itself, when the request did not reach the controller, has the general status `0x01`
   and an extended status of the Connection Manager (§7, `RouteFailed`).
5. **The tag's path** (Volume 1, Appendix C, §C-1.4 "Segment Types"; 1756-PM020, "Tag
   Segments"): each name of the tag is an ANSI extended symbol segment (`0x91`, the name's length
   in bytes, the name, a pad byte when the length is odd; §C-1.4.5 "Data Segment"), and each
   index a member logical segment: `0x28` and one byte up to 255, `0x29 0x00` and a UINT up to
   65,535, `0x2A 0x00` and a UDINT beyond (§C-1.4.2 "Logical Segment").
6. **The Logix tag services** (1756-PM020, "Logix 5000 Data Access", the CIP services):
   - `Read Tag` (`0x4C`): the number of elements (UINT). The reply's data is the type (UINT; for
     a structure `0x02A0` and the structure's handle, UINT) and the elements.
   - `Read Tag Fragmented` (`0x52`): the number of elements (UINT) and the byte offset (UDINT).
     A reply whose general status is `0x06` (partial transfer) holds a part; the runtime asks
     for the rest from the offset it reached, until a reply has status 0.
   - `Write Tag` (`0x4D`): the type (UINT, a structure's with its handle), the number of elements
     (UINT) and the data.
   - `Write Tag Fragmented` (`0x53`): as `Write Tag`, with the byte offset (UDINT) after the
     number of elements; the runtime writes data longer than one request can carry in parts of
     whole elements.
   - The runtime keeps each request and each expected reply within 480 bytes of CIP data, which
     every Logix controller takes in an unconnected message, and reads or writes more with the
     fragmented services.
7. **Many reads in one request** (Volume 1, Appendix A, the common service
   `Multiple_Service_Packet`, `0x0A`, to the Message Router, class `0x02` instance 1, path
   `20 02 24 01`): the number of requests (UINT), each request's offset from the start of that
   number (UINT), and the requests. The reply's data holds the number of replies, their offsets
   and the replies; its general status is `0x1E` (embedded service error) when one of them
   failed, each failure then in its own reply. The cyclic exchange reads its points this way, as
   many as fit (§5 item 4).
8. **The identity of the controller** (Volume 1, chapter 5, the Identity object, class `0x01`):
   the diagnosis reads instance 1 with `Get_Attribute_All` (`0x01`) through the route (§8 item 4).

## 3. What may be reached

1. A cyclic connection reaches the host and port that `enip.toml` names. That file is the
   engineer's own list of what the runtime exchanges, as `ads.toml` is for the ADS client, so no
   other list is needed.
2. A message block reaches what the program puts into its `Host` and `Port`, so `[runtime.sockets]
   connect` must allow it, as for a `TcpClient` (specification 49 §3): for example
   `connect = ["10.0.0.5:44818"]`. The same entries, names and networks apply, with the same rules.
   A host the list does not allow is refused with `NotAllowed` and the entry to add (§7).

## 4. Tag names and types

1. **A tag name** is written as in the Logix program: names joined by dots, each name of letters,
   digits, underscores and colons, starting with a letter or an underscore, at most 255
   characters; an index after a name in brackets, with up to three numbers from 0 to 4,294,967,295
   separated by commas. A program's tag is `Program:<program>.<tag>`, and a module's tag such as
   `Local:1:I.Data` is written as the controller names it. Examples: `Line_Speed`, `Recipe[3].Temp`, `Matrix[1,2]`,
   `Program:MainProgram.Count`, `Motor.Status.Running`. A name that breaks the rules is refused
   before anything is sent (`BadTag`, §7). The tag may name a member of a structure or an element
   of an array; the controller resolves it.
2. **A cyclic point's type** is the type of its global. The runtime reads the tag once when its
   connection opens and checks the controller's type against the global's:

   | truST global | Logix tag |
   |---|---|
   | `BOOL` | `BOOL` (`0xC1`) |
   | `SINT`, `INT`, `DINT`, `LINT` | `SINT` (`0xC2`), `INT` (`0xC3`), `DINT` (`0xC4`), `LINT` (`0xC5`) |
   | `USINT`, `UINT`, `UDINT`, `ULINT` | `USINT` (`0xC6`), `UINT` (`0xC7`), `UDINT` (`0xC8`), `ULINT` (`0xC9`) |
   | `REAL`, `LREAL` | `REAL` (`0xCA`), `LREAL` (`0xCB`) |
   | `BYTE`, `WORD`, `DWORD`, `LWORD` | the bit string of the same width (`0xD1` to `0xD4`), or a signed or an unsigned integer of that width; the bits pass unchanged |
   | `STRING[n]` | `STRING`, or a string type of the user's: a structure of a length (`DINT`) and the characters |
   | `ARRAY[..] OF` one of the above | an array of that type with at least as many elements; the runtime exchanges as many as the global holds, from the element the tag names (from the first when it names none) |
   | `ARRAY[..] OF BOOL` | a `BOOL` array, whose controller packs 32 to a `DWORD`: the global holds a multiple of 32 elements, element `i` being bit `i mod 32` of `DWORD` `i / 32` |

   - The type codes are those of Volume 1, Appendix C, §C-6.1 "Elementary Data Types";
     1756-PM020 gives Logix's `STRING`, a structure (`0x02A0`) with the handle `0x0FCE`, 88 bytes:
     the length (`DINT`), 82 characters and 2 pad bytes.
   - A signed and an unsigned type never match, nor two widths: the runtime would change the
     value without saying so. The point fails with `TypeMismatch` and the types in words, for
     example `tag Line_Speed is DINT in the controller, Speed is UDINT: declare Speed as DINT`.
   - The elements of an array are in the order of their indices, the last index changing
     fastest, in the program as in the controller.
   - A string longer than the global's capacity is cut to it, and one longer than the
     controller's string holds (82 characters in a Logix `STRING`) is cut to that when written;
     the runtime writes a string with its length and pads the rest of the controller's
     characters with zeros. The controller stores one byte per character (`ISO 8859-1`).
     A global of type `STRING[n]` keeps the whole characters that fit in n UTF-8 bytes.
   - A `WSTRING`, a structure, an enumeration and an instance have no Logix type a point can take,
     so the configuration is refused at start, naming the point. A structure's members are bound
     each by its own point, for example `Motor.Status.Running`.
3. **A message's data** is the controller's bytes, exactly as the reply carries them after the
   type, or as the write carries them (§6 item 4). The program lays a variable over them, for
   example with `MEMCPY` or a structure of the same layout.

## 5. The cyclic exchange

1. **Activation.** `runtime.toml` switches it on:

   ```toml
   [runtime.enip]
   enabled = true
   config_path = "enip.toml"
   ```

   `enabled` is `false` when absent, and `config_path`, relative to the project folder, is
   `enip.toml`. With `enabled = true`, a missing or malformed file stops the start with the
   file's error, as for `ads.toml`.
2. **`enip.toml`** lists the connections and their points:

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

   | Key | Default | Meaning |
   |---|---|---|
   | `name` | required | the connection's name, unique, letters, digits, `_` and `-`; its link is `enip:<name>` (§9) |
   | `host` | required | the controller's address, or its Ethernet module's |
   | `port` | `44818` | the TCP port |
   | `slot` | `0` | the controller's slot in the chassis, 0 to 255; 0 on a CompactLogix |
   | `cycle_ms` | `100` | how often the points are exchanged, at least 10 |
   | `timeout_ms` | `1000` | how long a connection attempt and a reply may take, at least 10 |
   | `retry_ms` | `5000` | how long the connection waits after a failure before it connects again, at least 100 |
   | `points` | required | at least one point |

   | Point key | Default | Meaning |
   |---|---|---|
   | `var` | required | a global of the program; each global is bound once in the file, whatever the case of its name |
   | `tag` | required | the tag (§4 item 1) |
   | `type` | none | the elementary type of the tag: `BOOL`, `SINT`, `INT`, `DINT`, `LINT`, `USINT`, `UINT`, `UDINT`, `ULINT`, `REAL`, `LREAL`, `BYTE`, `WORD`, `DWORD`, `LWORD` or `STRING`. With it, truST declares the global (specification 11, "Communication apply mutation and security") |
   | `access` | `read` | `read` (from the controller into the global), `write` (from the global to the controller) or `read_write` |

   Any other key, a duplicate name or `var`, a malformed tag, a value out of range, a file with no
   connection and a connection with no point are refused when the file is read, naming the
   connection, the point and the key.

   Nobody knows the type of a tag before the controller answers, so a point can say it: Devices &
   Connections asks for the type of each variable and declares the global in
   `src/generated/ethernet_ip.st`, unless the program declares it itself. A point without a `type`,
   such as an array, needs a global that the program declares. The type of the global stays the one
   that counts (§4 item 2): `type` declares, it converts nothing. (22 December 2026: a controller
   added on the canvas gave a runtime that refused to start until the user wrote the global.)
3. **Binding at start.** Each `var` names a global of the program, of a type of §4 item 2;
   otherwise the start fails, naming the point. A global `<var>_quality` of type
   `Comm.PointQuality` (`Stale` 0, `Good` 1, `Error` 2), when the program declares one, takes the
   point's quality; one of another type fails the start, and so does a constant that a `read` or
   `read_write` point or a quality would fill.
4. **The exchange.** One worker per connection, beside the scan, so that a scan never waits for
   the network:
   - it connects, registers a session, and reads each point once to learn its type (§4 item 2);
   - TCP keep-alive sends up to three probes, the first after 30 s of silence and the rest
     5 s apart (specification 49 §8 item 6);
   - then every `cycle_ms` it writes what waits to be written, and then reads every `read` and
     `read_write` point, packing as many reads into one `Multiple_Service_Packet` as fit within
     480 bytes of request and of expected reply; a point whose reply is larger is read alone,
     with `Read Tag Fragmented`;
   - after each scan's inputs are read, the runtime puts the latest value of each `read` or
     `read_write` point whose quality is `Good` into its global and each point's quality into
     its `_quality` global. After the program ran, before the outputs are written, it takes
     the value of each `write` and `read_write` point's global;
   - a `write` point is written when its global changed since the runtime last took it, and once
     after each connection, so that the controller has the program's value. The worker writes
     the latest value it took without waiting for another scan. A newer value that waits goes
     in its place. A restart of the program drops both;
   - a controller that connects while the program is stopped or faulted gets nothing before the
     program's next scan (specification 11, "Points that are read and written");
   - a `read_write` point is written only when the program, a tool or the HMI changes its global,
     even before the first scan. The runtime notes what the global holds at each program start
     and after it puts a reading there, including a string cut to fit. Until a write is done,
     the point's reads do not overwrite the global. Specification 11, "Points that are read and
     written", has the whole rule, which the ADS and the OPC UA client follow too;
   - when an online change replaces a global's type, even just its name or the bounds of a
     subrange of the global or its elements, the point drops its last reading, any waiting write
     and the value kept for the next connection. It starts again with the changed program's value;
   - a `REAL` or `LREAL` that is not a finite number cancels any waiting write and is never
     sent. The point shows `Error` with `BadInput` and the text `<var> is not a finite number`
     until a finite value is written, even if it is the same number that waited;
   - a point whose tag the controller reads in more than one reply (a long array or a string
     array) is read alone, never packed with other points;
   - a session that sent nothing for 1 s, as one whose points are only written, reads the tag of
     its first point, so that a controller that is gone shows there too; any answer shows that the
     controller is there.
5. **Quality.** `Good`: the point's latest read succeeded within `timeout_ms` plus two cycles;
   for a `write` point, which has no value to age, the connection is open, its type was learned
   and its latest write did not fail. `Stale`: no value yet, the connection is down, or the
   latest value is older than that; the global keeps its last value. `Error`: the point itself
   failed, for example its tag does not exist or its type does not match, or its global holds a
   value that cannot be written (item 4); the connection carries on with the other points and
   tries the point again at each connection.
6. **Failures.** A connection that fails closes, waits `retry_ms` and connects again; its points
   are `Stale` meanwhile. A reply that does not come within `timeout_ms` closes the connection
   (`NoReply`), since a later reply could otherwise be taken for the next request's.
   In a turn with no exchange, the worker looks at the socket once without waiting or taking
   any bytes. An end of stream or an error ends the connection with its cause as a failed
   exchange does. The controller only answers requests. If bytes wait when no request is
   outstanding, the connection is out of step and the worker ends it with `ConnectionLost`.
7. **Stopping.** When the runtime shuts down, each worker finishes what it is doing, an attempt
   to connect or a request, which takes at most `timeout_ms`, and sends no further request: a tag
   read or written in parts is one request, whose parts share that time, so that no tag is left
   half written. It then ends its
   session (`UnRegisterSession`) and closes its connection, and the connection's link records what
   it counted and the end of its session in the event store (§8 item 2). A resource that stops and starts again keeps its
   connections, as the ADS and OPC UA clients do; the program sees their values again at its
   first scan.

## 6. `Comm.EnipMessage`

```iecst
FUNCTION_BLOCK EnipMessage
VAR_INPUT
    Execute : BOOL;
    Host : STRING[80];
    Port : UINT := 44818;
    Slot : USINT;
    Service : EnipService := EnipService#ReadTag;
    Tag : STRING[120];
    Elements : UINT := 1;
    Timeout : TIME := T#5s;
END_VAR
VAR_IN_OUT
    Data : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Busy : BOOL;
    Done : BOOL;
    Error : BOOL;
    ErrorID : EnipError := EnipError#None;
    LastError : STRING[120];
    Status : USINT;
    ExtStatus : UINT;
    Received : UDINT;
    DataType : UINT;
    State : LinkState := LinkState#Unknown;
END_VAR
```

`EnipService` is `(ReadTag := 0, WriteTag := 1)`. The block is in the Comm library beside the
socket blocks, and the runtime runs it between the scans as it runs them (specification 49 §2):

1. **A message starts** at a rising edge of `Execute` while `Busy` is FALSE; an edge while `Busy`
   is TRUE is ignored, as MSG ignores one while it is enabled. The call sets `Busy`. Before the
   next scan the runtime takes the inputs as they are then, and for a write the bytes of `Data`
   (item 4), sets `Error` FALSE and `ErrorID` `None`, and starts the message. `Host`, `Tag` and
   the rest may change after that without changing the message.
2. **The outputs** are written before each scan in which the program called the block in the
   scan before, as for the socket blocks (specification 49 §4 item 2), so that a block called
   only now and then misses no result:
   - `Done` is TRUE for one write after the message succeeded, and `Busy` FALSE;
   - `Error` and `ErrorID` say why it failed, and stay until the next message starts; `LastError`
     keeps its text until a later message fails (§7);
   - `Status` and `ExtStatus` are the reply's CIP general status and its first extended status
     word, 0 without a reply, as MSG's `ERR` and `EXERR` give them;
   - `DataType` is the tag's type code from the reply (`16#00C4` for a `DINT`, `16#0FCE` for a
     Logix `STRING`, a structure's handle for another structure);
   - `Received` is the number of bytes a read put into `Data`, 0 for a write;
   - `State` is the block's link state (§9).
3. **A read** (`ReadTag`) reads `Elements` elements from `Tag`, with `Read Tag Fragmented` when
   they do not fit in one reply. The bytes go into `Data` from its first element. When `Data`
   holds fewer bytes than came, nothing is written and the message fails with `NoRoom`.
4. **A write** (`WriteTag`) needs the tag's type, so the runtime reads one element of `Tag` first,
   once per session, and keeps its type and element size. It then writes `Elements` elements,
   the first `Elements` × the element's size bytes of `Data`, in parts with `Write Tag
   Fragmented` when they do not fit in one request. A `Data` shorter than that fails with
   `NoRoom` before anything is written.
5. **Checks before sending:** an empty `Host`, an `Elements` of 0 and a malformed `Tag` fail at
   once (`BadInput`, `BadTag`), and so does a host that `[runtime.sockets] connect` does not allow
   (`NotAllowed`, §3 item 2). A `Data` that the runtime cannot reach fails with `NoBuffer`, as a
   socket block's buffer does (specification 49 §7).
6. **The session.** Each block keeps its own TCP connection and session to its host, so that the
   next message does not connect again, as a cached MSG connection does. The runtime ends the
   session and closes the connection 60 s after the last message, when the next message names
   another `Host`, `Port` or `Slot`, when the connection fails, and when the program stops or an
   online change removes the block. A Logix controller closes a connection idle for 120 s by
   default, so 60 s keeps the runtime the one that closes it.
7. **`Timeout`** bounds the whole message: connecting, the session, and every reply. A message
   that is not done within it fails with `NoAnswer` while connecting and `NoReply` after, and its
   connection closes. The runtime takes at least 10 ms.

## 7. Errors

`Comm.EnipError` names each cause, so that a program can react to it. `LastError` says what
happened, and the link's latest error is the same text (§9). The runtime gives a link's latest
error with its cause's name and what to check, as this table gives them, so Devices & Connections
shows all three without a rule of its own. A cyclic point's error and the events name the same
causes (§5 item 5, §8). A text is cut to 120 characters. `<host>:<port>` is followed by
`(EtherNet/IP)` for port 44818, as specification 49 §7 item 1 does.

| `ErrorID` | Value | `LastError` | What to check |
|---|---|---|---|
| `None` | 0 | empty | |
| `NotAllowed` | 1 | `not allowed: <host>:<port> is not in [runtime.sockets] connect` | the entry to add to `runtime.toml`, which the text names |
| `CannotResolve` | 2 | `cannot resolve <host>` | the name's spelling; the DNS servers of the computer |
| `Refused` | 3 | `connection refused by <host>:<port>` | whether the address is the controller's or its Ethernet module's, and the port: a Logix controller serves EtherNet/IP on 44818 |
| `NoAnswer` | 4 | `no answer from <host>:<port> within <Timeout>` | whether the controller is on and the address right; a firewall that drops the connection |
| `Unreachable` | 5 | `no route to <host>`, or `network unreachable for <host>` | the computer's network: the cable, the address and network mask, the gateway |
| `ConnectionLost` | 6 | `connection lost to <host>:<port>: <reason>`, or `closed by <host>:<port>` | the controller or a device between ended the connection: the module's limit of connections, a restarted module, a firewall's idle timeout |
| `NoReply` | 7 | `<host>:<port> sent no reply within <Timeout>` | the controller's load, the network's; a longer `Timeout` or `timeout_ms` |
| `SessionRefused` | 8 | `<host>:<port> refused the session: <status> (16#<code>)` | whether the device speaks EtherNet/IP explicit messages; its limit of sessions |
| `RouteFailed` | 9 | `<host> cannot reach slot <slot>: <status> (16#01, 16#<ext>)` | `Slot`, the controller's slot in the chassis, 0 on a CompactLogix; whether `Host` is the Ethernet module of the controller's chassis |
| `TagNotFound` | 10 | `tag <tag> not found in the controller: <status> (16#<code>)` | the tag's name as the controller has it, a program's tag as `Program:<program>.<tag>`; its External Access, which must not be None |
| `TypeMismatch` | 11 | `tag <tag> is <type> in the controller, <var> is <type>: declare <var> as <type>`, or for a write the controller's refusal `<status> (16#FF, 16#2107)` | the type of the variable (§4 item 2) |
| `OutOfRange` | 12 | `tag <tag> has fewer elements than asked: <status> (16#FF, 16#<ext>)` | `Elements`, or the array's size; the index in the tag's name |
| `AccessDenied` | 13 | `the controller refused <tag>: <status> (16#<code>)` | the tag's External Access: Read/Write for a write; a constant or a safety tag is not written |
| `NoRoom` | 14 | `Data holds <n> bytes, the reply has <m>`, or `Data holds <n> bytes, the write needs <m>` | the size of `Data`, or `Elements` |
| `BadTag` | 15 | `tag '<tag>' is not a tag name: <why>` | the tag's name (§4 item 1) |
| `BadInput` | 16 | `Host is empty`, or `Elements is 0` | the block's inputs |
| `CipError` | 17 | `<tag>: <status> (16#<code>[, 16#<ext>])` | the status's meaning, which the text names (Volume 1, Appendix B) |
| `BadReply` | 18 | `<host>:<port> sent a reply that is not EtherNet/IP: <why>` | whether the device at that address is a Logix controller or its module |
| `NoBuffer` | 19 | `no Data: <why>` | pass a variable that keeps its value between the scans |
| `Other` | 20 | `<what failed>: <the operating system's reason>`, or `the message's worker stopped` | the operating system's reason, which the text gives; for a stopped worker, that the next message starts a new one (item 4) |

1. **The general status in words** (Volume 1, Appendix B): `0x01` connection failure, `0x02`
   resource unavailable, `0x03` invalid parameter value, `0x04` path segment error, `0x05` path
   destination unknown, `0x06` partial transfer, `0x07` connection lost, `0x08` service not
   supported, `0x09` invalid attribute value, `0x0A` attribute list error, `0x0C` object state
   conflict, `0x0F` privilege violation, `0x10` device state conflict, `0x11` reply data too
   large, `0x13` not enough data, `0x14` attribute not supported, `0x15` too much data, `0x16`
   object does not exist, `0x1A` routing failure, request too large, `0x1B` routing failure,
   reply too large, `0x1E` embedded service error, `0x1F` vendor specific error, `0x20` invalid
   parameter, `0x26` path size invalid, `0xFF` general error; another code reads `status 16#<code>`.
2. **The extended status in words:** with `0x01`, the Connection Manager's (Volume 1, chapter 3):
   `0x0204` unconnected request timed out, `0x0205` parameter error in unconnected request,
   `0x0206` message too large for unconnected send, `0x0311` port not available, `0x0312` link
   address not valid, `0x0315` invalid segment in the path, `0x0318` link address to self
   invalid; with `0xFF`, Logix's (1756-PM020): `0x2104` offset beyond the end of the tag,
   `0x2105` number of elements beyond the end of the tag, `0x2107` data type does not match the
   tag.
3. **Which cause a status is:** `0x01` is `RouteFailed`; `0x04` and `0x05` are `TagNotFound`;
   `0xFF` with `0x2107` is `TypeMismatch`, with `0x2104` or `0x2105` `OutOfRange`; `0x0F` is
   `AccessDenied`; every other is `CipError`.
4. **A worker that stopped.** A block's messages run on a thread of their own (§6). When that
   thread ends without answering the message it holds, because it panicked or its channel
   closed, the block does not stay `Busy`: in the first scan after the runtime sees it, the
   message fails with `Other` and the text `the message's worker stopped`; `Error` is TRUE and
   `Busy` FALSE in that scan; `Status`, `ExtStatus`, `Received` and `DataType` are 0, as for any
   failure without a reply; and the block's link is `Failed` with the same text and records a
   `failed` event (§8 item 2). The next message starts a new worker.

## 8. Fault tracing

1. **A named cause and words:** `ErrorID`, `LastError` and each point's quality text (§7).
2. **The history:** the runtime records events of type `enip` in its event store, which
   `events.tail` and `ctl events` read (specification 11):
   - `connected`: a session opened, with the host and port, the slot, the session handle and,
     after failures, `attempts` and `down_ms` as specification 49 §8 item 2 gives them;
   - `failed`: the first failure after the link was up or started, and each change of the cause
     after it, with the cause, the text and the attempts so far; further failures for the same
     cause are counted, not recorded;
   - `closed`: a session ended, with its cause (`None` when the runtime ended it: idle, a changed
     host, a stop) and how long it was open;
   - `point_failed` and `point_recovered`: a cyclic point's quality became `Error`, with the cause
     and the text, and later `Good` again; each point records the first of each and each change
     of its cause;
   - each event has the members `link`, `event`, `peer` (`<host>:<port>`), `slot`, `session`,
     `point`, `error`, `text`, `attempts`, `down_ms`, `open_ms`, `repeats` and `time_ns`, as they
     apply.
     For example `{"type": "enip", "link": "enip:line1", "event": "failed", "peer":
     "192.168.1.10:44818", "slot": 3, "error": "RouteFailed", "text": "192.168.1.10 cannot
     reach slot 3: connection failure, link address not valid (16#01, 16#0312)", "attempts": 1,
     "time_ns": 2000000000}`.
   - **How often**, as for every link (specification 49 §8 item 2): a link records an event of a
     kind at once. For a minute after it, the link counts further events of that kind instead of
     recording them. When the minute ends, it records the last of them, with how many came as
     `repeats`, and waits twice as long before it records the next, up to an hour. A minute
     without one ends the doubling: when the last of them came a minute or more before the wait
     ended, or none came, the next is recorded at once again. So a controller that is switched
     off, or a point that fails and recovers all night, leaves some thirty events of a kind, not
     thousands. The other events of the store, faults included, keep their room. The kinds count
     apart, and the points of a connection count apart: `connected`, `failed` and `closed` each
     count for the whole link, and `point_failed` and `point_recovered` each count for each
     point, by its `var`. So a second point that fails within the minute of the first is recorded
     at once, with its own name and cause, and the same point failing again is counted. The
     points of a connection are those of its file, which is finite, so the history stays bounded:
     a connection counts at most three kinds and, for each of its points, two.
   - When the program stops or restarts, or an online change removes the block, the block's link
     records at once the last event of each kind that it counted, with its `repeats`, and then
     `closed` for a session still open, so that nothing is lost. So does the link of each cyclic
     connection when the runtime shuts down (§5 item 7): its worker ends the session, and the
     runtime hands the connection's records to the event store before it lets the connection
     go, the last event of each kind and point that it counted with its `repeats`, and then
     `closed` with no cause. That `closed` is recorded whatever the link recorded of the kind
     before, and is not counted with it.
3. **The traffic** (build step 2): each link keeps its latest frames, as a socket block keeps its
   bytes (specification 49 §8 item 3), the newest 64 KiB and at most 4,096 frames, each with its
   time and direction, which `comm.traffic` reads and saves as a pcapng file that Wireshark
   decodes as EtherNet/IP.
4. **The diagnosis** (build step 3): for a link, the runtime tests each step and reports the
   first that fails with its cause and what to check: the name resolves; the TCP port answers;
   the device answers `ListIdentity` and is who (vendor, product, revision); a session registers;
   the route reaches the slot, whose Identity object names the controller; and, for a point or
   the block's `Tag`, the tag reads, with its type.

## 9. Each connection and block is a link

Each cyclic connection is a link of specification 42 named `enip:<name>`, and each message block
one named `enip_msg:<path>`, `<path>` its instance path:

| State | Cyclic connection | Message block |
|---|---|---|
| `Unknown` | | before its first message |
| `Connecting` | connecting or registering its session, before its first failure | its message is connecting |
| `Connected` | the session is open and no point is in `Error` | its session is open |
| `Degraded` | the session is open and a point is in `Error` | |
| `Failed` | after a failure, until it connects again | after a failed message, until one succeeds |
| `Disabled` | | its session closed after its idle time |

- Its latest error is the latest cause's text (§7).
- Its `Detail`, for a cyclic connection: `<host>:<port> slot <slot>, <n> points, cycle <ms> ms`,
  and while degraded the points in error, for example `192.168.1.10:44818 slot 0, 12 points, 1
  in error: line1_speed`; failing, the attempts and when the next comes, as specification 49 §9
  words them; for a block: `<host>:<port> slot <slot>` and its last tag.
- `Comm.Link`'s `Enable` and `Test` do not reach these links, as for the other client links.

## 10. Record and replay

A cycle trace, and the flight recorder's, keep what the runtime wrote into the program between
the scans, and a replay writes it back at its cycle (specification 48 RU-59, RU-60 and Appendix
C, C.6). What the driver writes is a change from source 8, a link, as the writes into the socket
blocks are (specification 49 §11):
1. **A block's outputs.** Each output of a `Comm.EnipMessage` that the runtime writes with a
   value other than the one it holds is a change of kind 1, a variable's write, of the cycle
   that the write precedes: `Busy`, `Done`, `Error`, `ErrorID`, `LastError`, `Status`,
   `ExtStatus`, `Received`, `DataType` and `State` (§6 item 2). An output it writes with the
   value it already holds changes nothing, and the trace keeps nothing of it.
2. **A read's bytes.** The bytes that a read puts into `Data` (§6 item 3) are one change of kind
   8, a write of part of a variable: the path of the variable that `Data` names, as the
   debugger names it, its type's name, the offset 0, and the bytes written. That variable is
   the array of bytes that starts where the reference points and holds its extent, such as
   `P1.Buf`, `P1.F.Data` or `P1.Rows[2]` (specification 49 §11). The bytes come before the
   block's outputs in the cycle's changes.
3. **A cyclic point.** The value that the runtime puts into the global of a point that reads,
   and the quality that it puts into the point's `_quality` global (§5 item 4), are changes of
   kind 1 of the cycle they precede, each when it changes what the global holds. The path is the
   global's name as the debugger names it.
4. **A replay** writes the changes back at their cycles, so that the program gets the same
   bytes, values, qualities and outputs in the same scans. A replay has no network: it opens no
   session, sends no message and needs no controller. A cycle whose changes outgrow the room a
   trace has for one cycle ends the recording `memory_full`, as for every change (RU-59,
   "Memory"); on a computer, that is a cycle whose changes pass 64 KiB.

## 11. Every runtime

**Specification 52.** Its step 6 moves `Comm.EnipMessage` and the cyclic driver into library code under its drivers' contract, with their traffic framing and diagnosis (RC-06, RC-14).

The protocol crate builds for every target. On a chip, the cyclic exchange and the message block
come with the chip step, which specifies first how its deployment record carries `enip.toml` and
the allow list, and how many connections and blocks a chip file gives (build step 4).

## 12. The guide and the tests

1. **The guide:** a page in the user guide's connections section explains both ways of working
   with a full example, and `enip.toml`'s reference lists every key.
2. **The example:** a runnable project, `examples/communication/ethernet_ip`, reads and writes a
   simulated controller's tags both ways; its test runs it.
3. **The tests:** the crate's tests check every frame byte by byte against frames worked out by
   hand from §2. The runtime's tests run the driver and the block against a simulated Logix
   controller on 127.0.0.1 that answers as one does, its error replies included: an unknown tag,
   a wrong type, an empty slot, a refused session, a reply that never comes and a closed
   connection.
4. **On a real controller:** a device-in-the-loop run against a ControlLogix or CompactLogix
   checks the same journeys before a release claims them on hardware.

## 13. Later steps

- Implicit (I/O) connections, produced and consumed tags, and connected explicit messages
  (`Forward_Open`), which raise the size of a message to 4,000 bytes.
- A route through more than one module (`path`), for a controller behind a second chassis.
- Micro800 controllers, which take a request without a route.
- Whole structures and reading a structure's template, and the generic CIP service of MSG.
- Language server hover for `enip.toml`. Specification 25 §5.9 covers its editor.
