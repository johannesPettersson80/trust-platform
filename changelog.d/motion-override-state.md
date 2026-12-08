### Fixed

- PLCopen Motion: `MC_SetOverride` with a velocity factor of 0.0 stops the virtual axis and keeps its state,
  as PLCopen requires, instead of writing Stopping into any axis, a faulted or unpowered one included.
