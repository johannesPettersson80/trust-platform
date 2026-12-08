### Added

- A program image built for a computer holds the text of the project's Structured Text sources, so tools can
  tell which files differ from the running program. `embed_source = false` under `[build]` in `trust-lsp.toml`
  leaves it out, and `true` puts it in a chip's image too.
