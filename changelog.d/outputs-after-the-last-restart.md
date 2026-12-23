### Fixed

- With `[runtime.fault] policy = "restart"`, or the watchdog's action `restart`, the outputs kept their last values for
  good once truST gave up restarting the program, although `[[io.safe_state]]` gave them safe values. They now take their
  safe values as soon as no restart follows: after the third attempt, and after a restart that fails itself. The policy
  `halt` keeps the outputs, as before. A device does the same, also after its watchdog reset it.
- A restart that fails, for example because `FB_init` divides by zero, now leaves the program's variables as they were.
  Before, they had their starting values, and a stop then saved those over the retained ones.
