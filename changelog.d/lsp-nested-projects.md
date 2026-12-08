### Changed

- The language server analyzes each project of a workspace folder on its own: every folder with a
  `trust-lsp.toml` is a project, a file belongs to the deepest one above it, and a project sees only its own
  files and libraries. In a folder of several projects, one project's `PROGRAM Main` no longer collides with
  another's, and completion offers only the project's own names.
