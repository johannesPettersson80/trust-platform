### Fixed

- A project folder made while the editor runs, such as a copied example with its own `trust-lsp.toml`, is
  found when one of its files opens; its files stayed in the enclosing project, with clashing names such as a
  second `PROGRAM Main`, until a restart.
