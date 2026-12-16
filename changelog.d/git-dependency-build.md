### Fixed

- `trust-runtime build`, `trust-runtime check` and `trust-dev test --project` build a project
  whose `trust-lsp.toml` has a `git` dependency. They refused the whole file before, while the
  editor used the dependency. The build now resolves `[dependencies]` with the language server's
  own resolver, by the same rules and codes, but offline: it takes a `git` dependency from the
  copy that the language server fetched into `.trust-lsp/deps/git`, at its pinned or locked
  commit, and never fetches it. A dependency that was never fetched, such as on a new CI runner,
  refuses the build with `L007`, its name and the command that fetches it,
  `trust-lsp check --project <dir>`.
- With `[build] dependencies_offline = true`, the language server no longer checks out a `git`
  dependency's commit or rewrites `trust-lsp.lock`, as specification 14 says; a copy that is at
  another commit reports `L007`.
