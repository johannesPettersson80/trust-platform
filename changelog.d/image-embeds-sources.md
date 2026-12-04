### Added

- A program image built for a computer holds the text of the project's Structured Text sources, as the image format
  always specified, so that a tool can tell which of a project's files differ from the program a runtime runs. Set
  `embed_source = false` under `[build]` in `trust-lsp.toml` to leave the text out, or `embed_source = true` to put it
  in a chip's image too.
