### Added

- Hovering a heading or a setting in `trust-lsp.toml` (also named `.trust-lsp.toml` or `trustlsp.toml`) in
  VS Code shows what it does: the project's sources, dialect and standard functions, its packages, libraries
  and targets, its warnings, indexing and telemetry, and the runtime that the editor reads values from, each
  with whether the file must give it and its default. A package's settings are named below the name that you
  give the package, such as `dependencies.MyLib.path`.

### Fixed

- The `trust-lsp.toml` reference no longer calls a library's `name` or a package's `version` required, and no
  longer says that `[[targets]]` entries override the build settings, which nothing reads.
