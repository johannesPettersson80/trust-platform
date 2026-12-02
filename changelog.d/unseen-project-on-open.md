### Fixed

- A project folder made while the editor runs, such as a copied example with its own `trust-lsp.toml`, is now found
  when one of its files opens, also when the file watcher missed its config file. Before, its files stayed in the
  enclosing project until the language server restarted, with that project's settings and its clashing names, such as
  a second `PROGRAM Main`.
