### Fixed

- Offline resolution of a `git` dependency that names no `rev`, `tag` or `branch`, in the language
  server under `[build] dependencies_offline = true` and in `trust-runtime build`, takes its commit
  from `trust-lsp.lock`, and reports `L007` when the lock records none, as specification 14 says.
  It took the repository's default branch as the cache last fetched it, so that a build without
  the lock could take another commit than the language server had locked.
