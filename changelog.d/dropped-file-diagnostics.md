### Fixed

- The Problems view in VS Code no longer keeps the errors of a closed file that left the language server's analysis
  until VS Code restarts: a closed file deleted on disk, a closed library file that the configuration stops naming,
  and the closed files of a removed workspace folder. The server's workspace diagnostics now clear such a file once.
