### Fixed

- `trust-runtime ctl config-set` sends a value that begins with `[` or `{` as JSON, so array and object keys
  such as `runtime_cloud.wan.allow_write` and `discovery.interfaces` can be set; a bracketed value that is not
  JSON is refused before connecting.
- When a key takes effect only after a restart, `ctl config-set` says so, and that the value belongs in
  `runtime.toml`.
