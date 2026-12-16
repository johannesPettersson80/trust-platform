### Changed

- The reference pages of `runtime.toml` list the settings of every section in a table written from
  the descriptions that the VS Code hover shows: each setting's kind, its default or `required`, and
  what it does, with its values. A test keeps the pages and the hover in step, and the pages now list
  the settings that they had missed, such as every setting of `[runtime.realtime]`,
  `[runtime.control] start_paused` and `[resource] max_statements_per_scan` (specification 25 §12.7).

### Fixed

- Runtime Cloud Profiles said that `[runtime.cloud] profile` must be given; the runtime takes `dev`
  without it. It also said that only cross-site writes need an `allow_write` rule under the `wan`
  profile, while every write to another runtime needs one.
- The hover of `[runtime.ads_server] max_string_bytes` gave it in bytes, for what the server
  publishes or accepts. It is the longest `STRING` that the server publishes, in characters: a
  global declared longer is not published.
- The OpenOT form of Devices & Connections called the ring's size a record capacity and refused
  sizes above 1,000,000. It is **Ring size (bytes)** and takes every size from 1 to 4,294,967,295
  bytes (specification 25 §5.9).
- `trust-runtime validate` and `check`, and VS Code's check of an open `runtime.toml`, accepted an
  OpenOT database table without `ca_cert_path`, which the runtime then refused to start. Reading
  the file now refuses it (specification 33).
- The runtime took an OpenOT ring larger than 4,294,967,295 bytes, the most that the ring's header
  records, and created a ring that every reader refused. Reading `runtime.toml` now refuses such a
  size, as `trust-runtime validate` and `check` show (specification 27 §12.4).
