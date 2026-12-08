### Fixed

- PLCopen Motion: `MC_Stop` aborts the on-going move and those buffered behind it, and while the axis is
  Stopping an aborting command is refused with `mcERR_InvalidState` and a buffered one waits, as PLCopen
  requires; the move went on during the stop. A power off aborts a held stop, and releasing a stop no longer
  takes an axis out of ErrorStop.
