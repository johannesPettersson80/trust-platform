### Fixed

- In a runtime's Web IDE, the Hardware tab saves its Web, OPC UA, mesh, discovery and
  runtime-to-runtime links. Each save was refused as `invalid json`, because it sent no file
  version. **Edit Link** opens the link's editor instead of an empty module inspector. The runtime
  sets the link's keys in `runtime.toml`, keeping every other line and comment, and refuses a result
  that is not a valid `runtime.toml`. A `runtime.toml` changed since Hardware read it is refused as a
  conflict instead of overwritten (specification 11, "Unified Web IDE hardware and settings
  interaction contract").
