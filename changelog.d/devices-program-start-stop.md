### Fixed

- Devices & Connections' `Start` and `Stop` of the program of a chip, or of another runtime that
  stays reachable while its program is stopped, now act: they answered "The action
  'runtime.program_start' is not available yet." They follow the sidebar's controller bar: a paused
  program offers `Resume` in Start's place, `Stop` asks before the outputs take their stop state,
  and a control that is not available says why. Before it sends, the panel reads the runtime's state
  again and sends nothing when it changed, and it sends one request to a runtime at a time.
