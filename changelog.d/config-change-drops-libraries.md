### Fixed

- A change to `trust-lsp.toml` takes effect at once in the editor: a library, library folder or dependency
  that the file no longer names leaves the project until it is named again. It stayed until the language
  server restarted.
