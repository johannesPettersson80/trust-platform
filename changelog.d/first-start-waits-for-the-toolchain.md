### Fixed

- The first Start of the Simulator on a computer without the truST toolchain no longer reports "A stale runtime or
  debug session blocked startup." while the Simulator comes up, when the toolchain's install takes longer than 15
  seconds. Start waits for the install that its launch runs, reports the Simulator running and opens Live Values.
