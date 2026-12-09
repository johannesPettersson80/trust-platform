### Fixed

- The Web IDE's Settings tab no longer writes over `simulation.toml` when it could not read the file, as when the
  runtime was busy: it wrote the one setting it saved over the whole file, which lost its plants and other settings.
  Where Settings finds no `simulation.toml`, the runtime now creates the file, and refuses the save when a file is
  there.
- After a save of a simulation setting whose answer was lost, every later save of a simulation setting in the Settings
  tab was refused as a conflict until the tab was loaded again. Settings now reads the file again after a save that
  failed or got no answer.
- A file created in the Web IDE no longer replaces a file that another writer created at the same path while the
  create ran.
