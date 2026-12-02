### Fixed

- The Problems view in VS Code no longer keeps the errors of a file that left the language server's analysis until VS
  Code restarts: a file deleted on disk, a library file that the configuration stops naming, the closed files of a
  removed workspace folder, and a closed file from outside every project. The server's workspace diagnostics now
  clear such a file once.
