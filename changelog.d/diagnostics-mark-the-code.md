### Fixed

- An error or a warning about a name, a literal or a `VAR_CONFIG` entry marks that code in the
  editor, and a build, `trust-runtime check` and `trust-lsp check` report the column where it begins.
  They took the space or the line end before the code (specification 14 §6.2).
