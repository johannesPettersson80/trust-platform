### Fixed

- The language server sent every closed file's diagnostics to VS Code again in full every two seconds on Windows,
  and on every system for a file whose path holds a character such as a parenthesis. It now answers unchanged for a
  file whose diagnostics did not change, as it did for other files.
