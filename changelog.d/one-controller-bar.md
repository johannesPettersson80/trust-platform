### Changed

- The truST side panel has one controller bar for every target, the Simulator, a runtime that
  VS Code starts and a runtime that runs elsewhere (specification 25 §6.1). It shows where the
  target runs and its state, then Connect or Disconnect for a runtime that VS Code does not start,
  Start, Stop and Restart (warm or cold), Download and Online Change, Compile and Debug. A control
  that cannot act now is disabled and says why, and Stop, Restart and Download ask first. The
  language server decides each control from the target's own state.
- Connect only connects: it no longer attaches a debug session, which armed every breakpoint of the
  workspace on a runtime that may run a machine. Debug attaches one, and End Debug ends it. A
  runtime that a debug session of the window is attached to is connected, and the Disconnect of
  Devices & Connections ends the connection too.
- The status bar shows the selected target and its state as the side panel's bar does, for example
  `truST: Line 3 running · debugging` (specification 25 §6.9).
- A Simulator whose last start failed stays stopped in red, and the side panel says why until the
  next Start.
