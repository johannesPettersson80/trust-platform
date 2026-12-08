### Fixed

- Devices & Connections canvas: a runtime reads `Running` or `Stopped` only from evidence of what its program
  does; otherwise `Status unavailable`, `Unknown` or `Authentication failed`, with why, and a simulator at a
  breakpoint reads `Paused`.
