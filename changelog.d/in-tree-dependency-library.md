### Fixed

- A library folder that a project holds and names, such as a `[dependencies]` package with its own
  `trust-lsp.toml`, is the project's library again: `trust-lsp check` and the editor no longer report its
  function blocks or variables as unused (W009), as every block of `plant_demo`'s HMI library did.
