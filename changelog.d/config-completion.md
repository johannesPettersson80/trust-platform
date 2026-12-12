### Added

- VS Code suggests what a project's configuration files take as you type, from the descriptions that their hover
  shows (specification 25 §12.4): in `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml`, `opcua_client.toml`,
  `fleet.toml`, `trust.toml` and `trust-lsp.toml`, a line that begins with `[` offers the file's sections, a key offers
  the settings of its section that it does not give yet, each with its kind and description, and a setting's value
  offers its fixed choices with what each means, `true` and `false`, and its default, selected first. In `io.toml`, a
  driver's `params` offers the settings of the driver that its entry names. The language server gives the same
  suggestions to other editors (specification 14 §6.6.12).
