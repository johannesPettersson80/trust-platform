### Fixed

- Devices & Connections canvas: a runtime reads `Running` or `Stopped` only from evidence of what its program does.
  A runtime that only another runtime reports, the project's runtime whose control endpoint is not in use, and a
  runtime whose `status` answer names no program state now read `Status unavailable` (before, `Running`, or `Stopped`
  from the project's configuration), and no search starts from them. Their inspector's State row says why nothing read
  their status, instead of `runtime is not running`. The project's runtime whose target does not answer reads
  `Unknown`, or `Authentication failed` after a refused token, with what the probe found, instead of `Stopped`. A
  simulator held at a breakpoint reads `Paused`, no longer `Running`.
