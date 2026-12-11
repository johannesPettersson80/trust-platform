### Added

- Hovering a heading or a setting in `ads.toml` in VS Code shows what it does: a connection's route
  settings, its points' addresses, types, direction and update mode, and an array's bounds, each
  with whether the file must give it and its default.

### Changed

- The `ads.toml` reference says that `transport = "secure"`, the default, and `auto_add_route = true`
  are reserved and do not connect yet, how the runtime derives `local_net_id` when it is left out,
  that `string_len` is in bytes, and that `allow_retain_read` is needed to read into a retained
  variable.
