### Fixed

- A Download or Online Change now detects when another client replaces the program during the
  build, even in a plain project folder where every program has install sequence zero.
- Devices & Connections now disables Start when the runtime reports that it has no program,
  just like the controller bar.
- If the runtime cannot confirm which program is installed, Start, Download and Online Change
  wait for a successful read. Stop stays available. Older runtimes that explicitly report
  the lookup as unsupported keep their existing controls.
- The sidebar and Devices & Connections share the controller connection. Connecting no longer
  starts the debugger. The runtime inspector offers program controls on controllers that stay
  reachable while stopped. Ending Debug keeps the controller connected.
- Start and Stop show progress while the controller is changing state. A queued command
  no longer reports that execution has already started or stopped.
