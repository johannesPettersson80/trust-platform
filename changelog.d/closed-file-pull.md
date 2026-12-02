### Fixed

- A file opened from outside every project folder and closed while the language server was still indexing the
  workspace could come back into the analysis, with its declarations and problems, until the server restarted:
  VS Code's last diagnostic request for the closing file read it back from disk. Only opening the file brings it
  back now.
