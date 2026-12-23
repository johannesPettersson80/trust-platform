# `enip.toml`

`enip.toml` lists the Logix controllers that the runtime connects to over
EtherNet/IP, and the tags of each controller that it binds to the program's
global variables: it reads them, writes them, or both, every `cycle_ms`. It is a
project source file. The runtime loads it when
[`[runtime.enip]`](runtime-toml.md#runtimeenip) in `runtime.toml` is enabled.

Unknown keys are rejected. The runtime refuses the file at start when a key, a
tag name or a value is wrong, and names the connection, the point and the key.
The page [EtherNet/IP](../../connect/external-systems/ethernet-ip.md) shows the
whole setup, and specification 50 defines the behavior.

## Minimal Example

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

The program declares `line1_speed` and `line1_setpoint` as global variables of
the type of the tags, here `DINT`. A point with a `type` needs no declaration:
Devices & Connections writes it in `src/generated/ethernet_ip.st`.

## Connection Entries

Use one `[[connections]]` entry per controller. The file has at least one.

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `name` | string | yes | none | The connection's name, unique in the file: letters, digits, `_` and `-`. Its link is `enip:<name>`. |
| `host` | string | yes | none | The controller's address, or the address of its Ethernet module. |
| `port` | integer | no | `44818` | The TCP port. |
| `slot` | integer | no | `0` | The controller's slot in the chassis, from `0` to `255`. A CompactLogix is slot `0`. |
| `cycle_ms` | integer | no | `100` | How often the points are exchanged, at least `10`. |
| `timeout_ms` | integer | no | `1000` | How long a connection attempt and a reply may take, at least `10`. |
| `retry_ms` | integer | no | `5000` | How long the connection waits after a failure before it connects again, at least `100`. |
| `points` | list | yes | none | The connection's `[[connections.points]]` entries; at least one. |

## Point Entries

Use nested `[[connections.points]]` entries under the owning connection.

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `var` | string | yes | none | The program's global variable that the tag binds. Each variable is bound once in the file. |
| `tag` | string | yes | none | The tag as the controller names it, such as `Line_Speed`, `Recipe[3].Temp` or `Program:MainProgram.Count`. |
| `type` | string | no | none | The tag's type, such as `REAL` or `DINT`. With it, truST declares the variable; without it, your program does. |
| `access` | string | no | `read` | `read` copies the tag into the variable, `write` copies the variable into the tag, `read_write` does both. |

A global `<var>_quality` of type `Comm.PointQuality`, when the program declares
one, takes the point's quality: `Stale` (0), `Good` (1) or `Error` (2).

## Supported Types

The point's type is the type of its variable. The runtime reads the tag once
when the connection opens and checks the controller's type against the
variable's. A signed and an unsigned type never match, nor do two widths.

| Variable | Tag |
| --- | --- |
| `BOOL` | `BOOL` |
| `SINT`, `INT`, `DINT`, `LINT` | `SINT`, `INT`, `DINT`, `LINT` |
| `USINT`, `UINT`, `UDINT`, `ULINT` | `USINT`, `UINT`, `UDINT`, `ULINT` |
| `REAL`, `LREAL` | `REAL`, `LREAL` |
| `BYTE`, `WORD`, `DWORD`, `LWORD` | the bit string of the same width, or an integer of that width |
| `STRING[n]` | `STRING`, a Logix string |
| `ARRAY[..] OF` one of the above | an array of that type with at least as many elements |
| `ARRAY[..] OF BOOL` | a `BOOL` array, in multiples of 32 elements |

A `WSTRING`, a structure, an enumeration and a function block instance have no
tag type a point can take. Bind the members of a structure one by one, for
example `Motor.Status.Running`.

## Reading, Writing and Quality

One worker per connection exchanges the points beside the scan, so a scan never
waits for the network. After the scan's inputs are read, the runtime puts each
point's latest value into its variable and its quality into its `_quality`
variable. After the program ran, it takes the value of each `write` and
`read_write` variable.

- A `write` point is written when its variable changed, and once after each
  connection, so that the controller has the program's value.
- A `read_write` point shares its value with the controller. The controller's
  value fills the variable when the program starts; the value that the variable
  is declared with, or has kept, is never written. When the program, a tool or
  the HMI changes the variable, the new value is written once, and until the
  controller has it, no older value of the controller replaces it.
- A `REAL` or `LREAL` that is not a finite number is never written; the point's
  quality is `Error` until a finite value is written.
- `Good` means the latest read succeeded within `timeout_ms` plus two cycles.
  `Stale` means there is no value yet, the connection is down or the value is
  older than that, and the variable keeps its last value. `Error` means the
  point itself failed, for example because its tag does not exist or its type
  does not match; the connection goes on with the other points.
- A connection that fails closes, waits `retry_ms` and connects again. A reply
  that does not come within `timeout_ms` closes the connection.

## Runtime Activation

`enip.toml` is loaded when `[runtime.enip]` is enabled:

```toml
[runtime.enip]
enabled = true
config_path = "enip.toml"
```

See [`runtime.toml`](runtime-toml.md#runtimeenip).
