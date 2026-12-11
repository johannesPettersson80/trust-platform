### Added

- Hovering `[build] debug` or `embed_source`, `[signing] key` or `[project] vendor_profile` in `trust-lsp.toml`
  in VS Code shows what the runtime does with it: the image that `trust-runtime build` compiles, the key that
  program images are signed with, and the rules that a CODESYS or an IEC project is compiled with, after what
  the editor does with a setting that both read.
- The `trust-lsp.toml` reference describes `[signing]`.
