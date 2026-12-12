# `opcua_client.toml`

`opcua_client.toml` lists the OPC UA servers that the runtime connects to as a
client, and the nodes of each server that it binds to the program's global
variables: it reads them, and writes those that the file allows. It is a project
source file, which Devices & Connections writes when you save an OPC UA client
connection. The runtime loads it when
[`[runtime.opcua_client]`](runtime-toml.md#runtimeopcua_client) in
`runtime.toml` is enabled.

Unknown keys are rejected. In VS Code, hovering a heading or a setting of
`opcua_client.toml` shows what it does, and the open file shows what the runtime
refuses in it as an error while you type ([Editing them in VS Code](index.md#editing-them-in-vs-code)).

## Minimal Example

```toml
[[connections]]
name = "line1"
endpoint_url = "opc.tcp://192.168.10.20:4840"
security_policy = "basic256sha256"
security_mode = "sign_and_encrypt"

[[connections.points]]
var = "line1_temperature"
node_id = "ns=2;s=Line1.Temperature"
type = "real"

[[connections.points]]
var = "line1_setpoint"
node_id = "ns=2;s=Line1.Setpoint"
type = "real"
access = "read_write"
```

The program declares `line1_temperature` and `line1_setpoint` as global
variables of the matching IEC type, here `REAL`.

## Connection Entries

Use one `[[connections]]` entry per OPC UA server. The file has at least one.

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `name` | string | yes | none | The connection's name, unique in the file. |
| `endpoint_url` | string | yes | none | `opc.tcp://` followed by the server's host and, usually, its port. |
| `security_policy` | string | no | `none` | `none`, `basic256sha256`, or `aes128sha256rsaoaep`. |
| `security_mode` | string | no | `none` | `none`, `sign`, or `sign_and_encrypt`. |
| `auth` | string | no | `anonymous` | `anonymous`, or `username` (also written `user_name` or `user`). |
| `username` | string | with `auth = "username"` | none | The user name that the runtime logs in with. |
| `password` | string | with `auth = "username"` | none | The password for `username`. The file holds it as plain text. |
| `trust_server_certificate` | bool | no | `false` | Trusts the server's certificate without checking it. |
| `poll_interval_ms` | integer | no | `250` | The publishing interval of the connection's subscription, at least `10`. |
| `timeout_ms` | integer | no | `2000` | Silence after which the values count as stale, from `1` to `60000`. |
| `points` | list | yes | none | The connection's `[[connections.points]]` entries; at least one. |

The policy `none` goes with the mode `none`; `basic256sha256` and
`aes128sha256rsaoaep` go with `sign` or `sign_and_encrypt`. Any other pair is
rejected. The case of a policy or a mode, and any `-` or `_` in it, do not
matter. With `auth = "anonymous"`, leave `username` and `password` out.

## Point Entries

Use nested `[[connections.points]]` entries under the owning connection.

| Key | Type | Required | Default | Notes |
| --- | --- | --- | --- | --- |
| `var` | string | yes | none | The program's global variable that the node binds. Each variable is bound once in the file. |
| `node_id` | string | yes | none | The node's ID, such as `ns=2;s=Line1.Temperature` or `ns=3;i=1001`. |
| `type` | string | yes | none | The node's data type; see below. |
| `access` | string | no | `read` | `read`, or `read_write` to also write the variable's value to the node. |
| `writable` | bool | no | none | The older form of `access`: `true` is `read_write`, `false` is `read`. Not together with `access`. |

A point that only writes, `access = "write"`, is rejected: the runtime reads a
node before it reports the point good.

## Supported Types

| `type` | Also written | Server type | Program variable |
| --- | --- | --- | --- |
| `bool` | `boolean` | Boolean | `BOOL` |
| `int` | `int16` | Int16 | `INT` |
| `dint` | `int32` | Int32 | `DINT` |
| `lint` | `int64` | Int64 | `LINT` |
| `uint` | `uint16` | UInt16 | `UINT` |
| `udint` | `uint32` | UInt32 | `UDINT` |
| `ulint` | `uint64` | UInt64 | `ULINT` |
| `real` | `float`, `float32` | Float | `REAL` |
| `lreal` | `double`, `float64` | Double | `LREAL` |
| `string` | | String | `STRING` |

The case of a type does not matter. When the runtime starts, it checks that each
point's variable exists and has a type that matches the point's.

## Reading, Writing and Staleness

Each connection subscribes to its readable points. The server sends a value
when it changes, at most once per `poll_interval_ms`, and the runtime applies it
at the start of the next scan. The subscription also samples the server's clock
(`Server_ServerStatus_CurrentTime`), which every server keeps current, so a live
server reports at every publishing interval and the runtime can tell a quiet
server from a lost one. When nothing arrives for `timeout_ms`, and for at least
three publishing intervals, the connection and its readable points become stale,
and their variables keep their last values. The next notification makes them
live again.

A `read_write` point writes the variable's value to the node whenever the value
changes. A `real` or `lreal` value that is not finite is never sent; the point
reports a fault instead.

## Certificates

With a security policy other than `none`, the client and the server sign their
messages with certificates. The client checks the server's certificate against
the certificates that it trusts: trust a server's certificate in Devices &
Connections, or set `trust_server_certificate = true` for a server that you
know, which also trusts a certificate that the client rejected before. The
server must trust the client's certificate as well; how depends on the server.

The client keeps its own key pair and the server certificates that it trusts or
rejected in the folder that the environment variable
`TRUST_RUNTIME_OPCUA_CLIENT_PKI_DIR` names, or else in
`trust-runtime-opcua-client` in the system's temporary folder, which a restart
may empty. Set the variable to keep them across restarts.

## Runtime Activation

`opcua_client.toml` is loaded when `[runtime.opcua_client]` is enabled:

```toml
[runtime.opcua_client]
enabled = true
config_path = "opcua_client.toml"
```

See [`runtime.toml`](runtime-toml.md#runtimeopcua_client).
