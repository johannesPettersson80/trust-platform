### Fixed

- A library folder that a project holds and names, such as a `[dependencies]` package kept in a folder inside the
  project with its own `trust-lsp.toml`, is the project's library again: `trust-lsp check` and the editor no longer
  report its function blocks as unused (W009), nor its unused variables. Before, its manifest made it a project of its
  own, so every function block of the example `plant_demo`'s HMI library warned. Such a package's files now follow
  the project's configuration, as an outside library's do, and a package's manifest is checked against its own folder.
