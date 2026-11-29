### Fixed

- The PLCopen OOP axis `MC_OopAxis` kept the axis in Stopping after `Stop` followed by a move that the stopping axis
  refused: `Release` released only the refused move, and the stop's block held the axis until `Stop` and `Release` ran
  again. `Release` now also releases a stop that still holds the axis under a later command, so the axis returns to
  Standstill.
