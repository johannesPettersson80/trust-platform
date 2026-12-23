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

Each global can have only one point in the file, even across connections.
The runtime ignores case and a leading `global.` when it compares `var` names.
If two points name the same global, such as `Speed` and `global.speed`, remove
one of the two. Different globals may read the same node.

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
| `sint` | `sbyte`, `int8` | SByte | `SINT` |
| `int` | `int16` | Int16 | `INT`, `SINT` |
| `dint` | `int32` | Int32 | `DINT` |
| `lint` | `int64` | Int64 | `LINT` |
| `usint` | `byte`, `uint8` | Byte | `USINT`, `BYTE` |
| `uint` | `uint16` | UInt16 | `UINT`, `USINT`, `WORD`, `BYTE` |
| `udint` | `uint32` | UInt32 | `UDINT`, `DWORD` |
| `ulint` | `uint64` | UInt64 | `ULINT`, `LWORD` |
| `real` | `float`, `float32` | Float | `REAL` |
| `lreal` | `double`, `float64` | Double | `LREAL` |
| `string` | | String | `STRING`, `WSTRING`, `CHAR`, `WCHAR`, an enumeration |

The case of a type does not matter. A node takes values of its own type alone, so a `read_write`
point on a node of the type SByte or Byte needs `sint` or `usint`; an `int` or a `uint` point reads
such a node, too. When the runtime starts, it checks that each point's variable exists and has a
type that matches the point's; a subrange, such as `INT (0..100)`, counts as its base type.

A variable that cannot hold a value keeps its own, and the point reports a fault
with the reason until a value fits: 300 for a `BYTE`, a number outside a subrange,
or a text of two characters for a `CHAR`. An enumeration takes the name of one of
its values, such as `Running`, in any case. A text longer than the variable's
`STRING` is cut to its length, and a text that is null at the server is an empty
one.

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

The device and the program share the value of a `read_write` point:

- The node's value fills the variable when the program starts. The value that
  the variable is declared with, or has kept, is never written to the node.
- When the program, a tool or the HMI changes the variable, the new value is
  written once. Until the node has it, no older value of the node replaces it
  in the variable.
- A restart of the program drops a change that still waits.

A `real` or `lreal` value that is not finite is never sent; the point reports a
fault instead. When the server refuses a value, or refuses to monitor a node,
only that point faults, and its fault gives the server's reason.

## Certificates

With a security policy other than `none`, the client and the server sign their
messages with certificates. The client checks the server's certificate against
the certificates that it trusts: trust a server's certificate in Devices &
Connections, or set `trust_server_certificate = true` for a server that you
know, which also trusts a certificate that the client rejected before. The
server must trust the client's certificate as well; how depends on the server.

The client is one OPC UA application: every session that it opens, for a
connection, a connection test, browsing, or a one-shot read or write, presents
the application URI `urn:trust:runtime:opcua:client` and the one certificate of
its certificate store, which names that URI. A server therefore trusts the
client once, for all of these.

A server that does not know this certificate yet refuses the connection, often
without a word. Devices & Connections then says **The server does not accept
truST yet**. Accept the certificate in the server's settings: most servers list
it under rejected or untrusted certificates by the name `truST OPC UA client`
and its thumbprint, which **Choose variables** shows. Other servers, such as
those of Siemens PLCs, take it as a file: **Save the certificate** writes it.
Then choose **Read again**.

The certificate store holds the client's key pair (`own/cert.der` and
`private/private.pem`, made when the store is first used), the server
certificates that it trusts (`trusted/`), and those that it rejected
(`rejected/`). It is `security/opcua/client-connections/` in the folder of the
project's runtime files: the project folder, or the program store's folder for
a runtime that runs from a program store. A restart, a deployment, and a
rollback keep it. The folder holds the client's private key: keep it private.
The client writes a `.gitignore` of `*` into it, so that git leaves it out of
the project's repository.

| Store | Used by |
| --- | --- |
| `<project>/security/opcua/client-connections/` | the runtime's connections, a connection test and browsing in Devices & Connections, `trust-runtime comm test` and `comm browse-symbols --project`, and `comm opcua-trust --project` |
| `trust-runtime-opcua-client` in the system's temporary folder | endpoint and server discovery, `comm browse-symbols` and `comm opcua-trust` without `--project` |

The environment variable `TRUST_RUNTIME_OPCUA_CLIENT_PKI_DIR` names another
folder, which every operation then uses.

To see or clear the server certificates that a project's client trusts, run
`trust-runtime comm opcua-trust list --project <project>` or `clear`, or the
command **Clear Trusted OPC UA Server Certificates** in VS Code, which acts on
the store of the active file's runtime project.

Versions up to 0.45 kept the store in the temporary folder for every project,
where a restart could empty it. After an upgrade, the client makes a new key
pair in the project's store at its first session, and each server must trust
the new certificate once.

## Runtime Activation

`opcua_client.toml` is loaded when `[runtime.opcua_client]` is enabled:

```toml
[runtime.opcua_client]
enabled = true
config_path = "opcua_client.toml"
```

See [`runtime.toml`](runtime-toml.md#runtimeopcua_client).
