### Added

- In VS Code, hovering a heading or a setting in `runtime.toml` shows what it is: its full name, the kind of
  value it takes, whether the file must give it, what it does, its default and allowed values, and a link to
  the file's reference page. The descriptions come from the runtime itself, so they match what it reads.
  truST adds nothing else to the file, so another extension's formatting or completion of TOML files keeps
  working alone.

### Fixed

- The `runtime.toml` reference no longer calls `[[resource.tasks]]` task overrides: the runtime checks those
  entries but does not apply them, and a program's tasks come from the `TASK` declarations of its
  `CONFIGURATION`.
