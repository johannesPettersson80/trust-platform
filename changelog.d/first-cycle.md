### Fixed

- A program's time begins with its first cycle. It began when the runtime loaded the program, so a runtime
  that took longer than a cycle to open its services, and a program that was started paused, reported missed
  cycles with the first one.
- `resume` runs a program that was started paused, with `--paused` or `start_paused = true`, in the control mode
  `debug` too. It answered `running`, but the program stayed paused.
