### Changed

- The truST side panel has one controller bar for every target, the Simulator, a runtime that
  VS Code starts and a runtime that runs elsewhere (specification 25 §6.1), drawn like VS Code's
  own debug toolbar. A square plug button to the right of the Target connects to or disconnects
  from a runtime that VS Code does not start. The status line says the state, for example
  `Disconnected`, `Connected · Empty` or `Connected · Running`, with `Debugger attached` or
  `Breakpoint` at its end, and its dot is green while VS Code is connected. A line under the bar
  appears only when the target needs attention, such as a runtime that cannot be reached. One toolbar holds
  Compile, Start or Stop in one place, Debug or End Debug, and Download or Online Change in one
  labelled place. A control that cannot act now is disabled and says why in its tooltip, and Stop
  and Download ask first. The language server decides each control from the target's own state.
- Connect only connects: it no longer attaches a debug session, which armed every breakpoint of the
  workspace on a runtime that may run a machine. Debug attaches one, and End Debug ends it. A
  runtime that a debug session of the window is attached to is connected, and the Disconnect of
  Devices & Connections ends the connection too.
- The status bar shows the selected target and its state as the side panel's bar does, for example
  `truST: Line 3 running · debugging` (specification 25 §6.9).
- A Simulator whose last start failed stays stopped in red, and the side panel says why until the
  next Start.

### Added

- The side panel's `Simulation speed` row works for a runtime that VS Code does not start: the speed
  changes at once on the connected runtime and is saved in the project's `simulation.toml`. Until
  it can change, the row says what to do first: `Connect first`, `Download first` or `Start first`,
  `Real time only` for a runtime with a real clock or real I/O, and the speed with the reason while
  the program is paused, for example `1× · Paused` (specification 25 §6.1, §6.7).
