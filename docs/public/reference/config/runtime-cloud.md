# Runtime Cloud Profiles

Runtime-cloud config keys for `runtime.toml` and the shipped example profile
files under `examples/runtime_cloud/`.

## Core Section

```toml
[runtime.cloud]
profile = "dev"
```

### `[runtime.cloud]`

<!-- settings: runtime.cloud -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `links` | section | — | Preferred transports between pairs of runtimes. |
| `profile` | text | `"dev"` | The security profile of Runtime Cloud. Values: **`"dev"`**: For local development. **`"plant"`**: For a secure plant or site deployment. Needs `[runtime.web] auth = "token"` and `tls = true`, or Runtime Cloud actions are denied. **`"wan"`**: For several sites, with explicit write rules. Needs `[runtime.web] auth = "token"` and `tls = true`, or Runtime Cloud actions are denied. |
| `site` | text | — | The site this runtime belongs to: 1 to 63 letters, digits, `-` and `_`, starting with a letter or digit. Runtimes of the same site name this runtime by its resource name, others as `<site>/<resource>`. Absent or `default-site`: the default site. |
| `wan` | section | — | Write rules for the `wan` profile: a write to another runtime is denied unless a rule here allows it. |

<!-- /settings -->

## Sites and Runtime IDs

Every runtime belongs to one site. A runtime names the runtimes of its own site, itself among them,
by their resource names, for example `runtime_c`, and a runtime of another site by
`<site>/<resource>`, for example `site-b/runtime_b`; a runtime of the default site is
`default-site/<resource>` to a runtime of another site. These IDs appear in action requests
(`connected_via`, `target_runtimes`), in the Runtime Cloud state and in the WAN allowlist's targets.
Discovery announces each runtime's site, so every runtime knows the site of the runtimes it
discovers.

```toml
[runtime.cloud]
profile = "wan"
site = "site-b"
```

Because the names are relative to the runtime's own site, a project whose runtimes are given a site
keeps the names it already uses for its own runtimes. A target is cross-site when its site differs
from the runtime's own site. The site is read when the runtime starts; `config.get` reports it as
`runtime_cloud.site`. In [Devices & Connections](../../connect/communication-panel.md#change-a-setting),
open the runtime's **Settings** and type `site`. Save and restart the runtime for the change to take
effect.

## WAN Allowlist Rules

In the `wan` profile a write to another runtime, `cfg_apply` or `cmd_invoke`, is denied unless a
rule of `allow_write` allows it, whether that runtime is in this runtime's site or in another;
reads need no rule, and nor does a write to this runtime itself. A denied cross-site write names
both sites in its refusal:

```toml
[runtime.cloud.wan]
allow_write = [
  { action = "cfg_apply", target = "site-b/*" }
]
```

### `[runtime.cloud.wan]`

<!-- settings: runtime.cloud.wan -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `allow_write` | list of sections | no write is allowed | The writes that the `wan` profile allows. Each entry names an action and the runtimes it may go to. |

<!-- /settings -->

### `[[runtime.cloud.wan.allow_write]]`

<!-- settings: runtime.cloud.wan.allow_write[] -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `action` | text | required | The write action to allow: `cfg_apply` or `cmd_invoke`. |
| `target` | text | required | The runtimes the action may go to: a resource name such as `runtime_b`, `<site>/<resource>` such as `site-b/runtime_b`, or a pattern with `*` at the start or the end, such as `site-b/*`. `*` alone matches every runtime. |

<!-- /settings -->

## Link Preference Rules

You can express preferred transports between runtimes:

```toml
[runtime.cloud.links]
transports = [
  { source = "runtime_a", target = "runtime_b", transport = "zenoh" }
]
```

### `[runtime.cloud.links]`

<!-- settings: runtime.cloud.links -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `transports` | list of sections | none | The preferred transport for each pair of runtimes. |

<!-- /settings -->

### `[[runtime.cloud.links.transports]]`

<!-- settings: runtime.cloud.links.transports[] -->

| Setting | Kind | Default | Description |
| --- | --- | --- | --- |
| `source` | text | required | The runtime the link starts at, as its resource name or `<site>/<resource>`. |
| `target` | text | required | The runtime the link goes to, written like `source`. |
| `transport` | text | required | The preferred transport. Values: **`"realtime"`**: A low-latency shared-memory or real-time link. **`"zenoh"`**: The Zenoh-based mesh. **`"mesh"`**: A generic mesh transport. **`"mqtt"`**: An MQTT broker. **`"modbus-tcp"`**: Modbus TCP. Also written `modbus_tcp`. **`"opcua"`**: OPC UA. **`"discovery"`**: The discovery and control path. **`"web"`**: The web and control proxy. |

<!-- /settings -->

## Shipped Example Profiles

The repository includes ready-to-read examples:

- `examples/runtime_cloud/runtime-a-dev.toml`
- `examples/runtime_cloud/runtime-b-dev.toml`
- `examples/runtime_cloud/runtime-a-wan.toml`
- `examples/runtime_cloud/runtime-b-wan.toml`
- `examples/runtime_cloud/runtime-plant.toml`
- `examples/runtime_cloud/runtime-wan.toml`

Use the example pack when you want complete runnable files instead of overlay
snippets.

## Related

- [Runtime Cloud](../../operate/runtime-cloud.md)
- [Runtime Cloud Federation](../../connect/runtime-to-runtime/runtime-cloud-federation.md)
