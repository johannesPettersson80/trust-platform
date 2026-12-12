### Fixed

- The `trust-runtime ui` console's settings menu persists a setting in `runtime.toml` again. It
  answered "Failed to persist setting" for every setting, as it read the whole file as one TOML
  value, and the runtime lost the change at its next start. It now writes the setting at its key,
  and the file keeps its comments, blank lines and layout.
- `trust-runtime fleet runtime add` writes the new runtime's `[[runtime]]` entry after the last one
  of `fleet.toml`, and the file keeps its comments and the order of its runtimes. The command wrote
  the whole file again, sorted by name and without its comments.
