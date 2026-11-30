### Fixed

- Devices & Connections no longer shows a runtime as `Running` or `Stopped` without evidence of what its program does.
  A runtime that only another runtime reports, one whose control endpoint is switched off, and one whose `status`
  answer names no program state now read `Status unavailable`, drawn dashed, and the summary no longer counts them as
  running; a runtime of these that reports an error still reads `Error`. On the canvas, the project's runtime whose
  target does not answer reads `Unknown`, or `Authentication failed` after a refused token, as in the panel, instead
  of `Stopped`, and its inspector's State row in the panel and the canvas gives what the probe found instead of
  `runtime is not running`. `No devices yet` now shows only on a runtime whose program runs.
