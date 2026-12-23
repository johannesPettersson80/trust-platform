### Fixed

- A program's time begins with its first cycle. It began when the runtime loaded the program, so a runtime
  that took longer than a cycle to open its services, and a program that was started paused, reported missed
  cycles with the first one. After a restart on a device, the time that the device waited before it counted as a
  missed cycle too.
- A program that is stopped and started again in VS Code's simulator begins its time at zero, and so do its simulated
  plants and scheduled events. They went on with the time at the stop.
- `resume` runs a program that was started paused, with `--paused` or `start_paused = true`, in the control mode
  `debug` too. It answered `running`, but the program stayed paused. The same holds for a `pause` that came just
  before the control mode changed to `debug`.
