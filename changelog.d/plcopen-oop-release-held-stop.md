### Fixed

- The PLCopen OOP axis `MC_OopAxis`: `Release` also releases a stop that still holds the axis under a later,
  refused move, so the axis returns to Standstill.
