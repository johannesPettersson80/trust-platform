### Added

- While `runtime.toml`, `io.toml`, `ads.toml` or `opcua_client.toml` is open in VS Code, the editor shows what the
  runtime refuses in it as an error, in the runtime's own words, in the file and in Problems, and updates it as you
  type (specification 25 §12.3). It is the check that Compile makes of the file: a misspelt setting is marked on its
  name, a value of the wrong kind on the value, a setting that a section leaves out on the section's heading, and a
  value that the runtime refuses on the setting that its message names, such as `cycle_interval_ms = 0` with
  `resource.cycle_interval_ms must be >= 1`. Before, these showed only after Compile or Start, as one issue for the
  whole file without its place. The language server gives the same error to other editors (specification 14
  §6.6.12).
