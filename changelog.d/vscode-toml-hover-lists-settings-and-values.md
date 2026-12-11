### Changed

- In VS Code, hovering a heading in `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml`,
  `opcua_client.toml`, `fleet.toml`, `trust.toml` or `trust-lsp.toml` lists the section's settings,
  one line each, with each one's kind, whether it is required, its values or what it does, and its
  default. A list of sections, such as `[[io.drivers]]`, and an entry that you name, such as
  `[services.recipe]` or a package in `[dependencies]`, list the settings that an entry takes.
- Hovering a setting of fixed choices, such as `[runtime.web] auth`, a driver's `on_error` or a
  plant's `model`, lists its values, each with what it means and the other spellings that the file
  accepts. The default stands on a line of its own, after the description, and a default that is a
  number is shown as a value, such as `500`.
- Hovering a diagnostic's code in `[diagnostics.severity_overrides]` of `trust-lsp.toml`, such as
  `W003`, lists the severities that it may take.
