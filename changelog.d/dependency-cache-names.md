### Changed

- The folders in which the language server keeps a project's `git` dependencies,
  `.trust-lsp/deps/git/<name>-<hash>`, are named with a hash that stays the same in every release
  (64-bit FNV-1a of the dependency's URL). The hash that they had could change with the Rust
  version that a release was built with. The language server fetches each `git` dependency once
  more into its new folder, and the old folders can be deleted.
