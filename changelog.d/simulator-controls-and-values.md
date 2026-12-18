### Fixed

- A slow status refresh can no longer delay Simulator Stop or restore a stale Running state.
  Stop ends the session that Start launched and leaves other debug sessions alone.
- The Structured Text editor shows live values while the PLC runs, including on the Simulator
  and while a debugger is attached. At a breakpoint it shows the paused frame's values.
  Continue resumes live updates.
