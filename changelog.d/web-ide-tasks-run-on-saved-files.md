### Fixed

- Web IDE: Build, Validate, Test and Deploy no longer run on older files than the open tabs show. When a
  tab's changes could not be saved (a conflict with another session, a read-only file or an offline
  draft), the task does not start, and its notice names each file to save or undo (specification 11,
  "Unified Web IDE task contract").

### Changed

- Web IDE: Build starts while the active tab shows errors, and the build reports the project's errors
  itself, as Build does in CODESYS and TwinCAT. Before, the browser refused it with "Fix N errors first",
  counting the active tab's errors alone.
