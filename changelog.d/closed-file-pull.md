### Fixed

- A file from outside every project folder, closed while the language server was still indexing, no longer
  comes back into the analysis with its declarations and problems until a restart. Only opening it brings it
  back.
