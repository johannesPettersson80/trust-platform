### Fixed

- The Problems view in VS Code no longer keeps, until VS Code restarts, the errors of a closed file opened from
  outside every project folder, or the errors under the old name of an open file renamed or deleted in VS Code's
  explorer. The language server's next workspace diagnostics clear such a file.
