### Fixed

- A `[dependencies]` package kept in a folder inside the project, with its own `trust-lsp.toml`, is the project's
  library again, as a library folder is: `trust-lsp check` and the editor no longer report its function blocks as
  unused (W009), nor its unused variables, and its names resolve in the project. Before, its manifest made it a
  project of its own, so every function block of the example `plant_demo`'s HMI library warned.
