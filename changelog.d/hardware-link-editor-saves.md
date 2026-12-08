### Fixed

- In a runtime's Web IDE, the Hardware tab saves its Web, OPC UA, mesh, discovery and runtime-to-runtime
  links; each save was refused as `invalid json`. Edit Link opens the link's editor. The runtime sets the keys
  in `runtime.toml`, keeping every other line and comment, refuses an invalid result, and refuses a file
  changed since it was read as a conflict.
