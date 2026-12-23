### Fixed

- With `[runtime.fault] policy = "restart"`, or the watchdog's action `restart`, the outputs kept their last values for
  good once truST gave up restarting the program, although `[[io.safe_state]]` gave them safe values. They now take their
  safe values as soon as no restart follows: after the third attempt, and after a restart that fails itself. The policy
  `halt` keeps the outputs, as before. A device does the same, also after its watchdog reset it.
- A restart that fails, for example because `FB_init` divides by zero, now leaves the program's variables as they were.
  Before, they had their starting values, and a stop then saved those over the retained ones. A chip with too little free
  memory for a copy of all variables keeps the retained ones.
- With the watchdog's action `restart` and `[runtime.fault] policy = "safe_halt"`, a scan that took too long no longer
  gives the outputs their safe values before the restart, and an output that refuses its safe value no longer prevents
  the restart. The watchdog's action alone decides what follows an expired deadline.
- A fault of a simulated plant or joint follows `[runtime.fault] policy` as every other fault does, and reaches the log.
  It only stopped the program: `safe_halt` made no output safe.
- The log names a fault once. One in a method that a screen called, and one of a restart that took too long, came twice.
- A scan that took longer than the watchdog allows, and that its action `restart` answers, is in the log and in the
  fault counter. The program started again with nothing that said why.
- A scan whose time runs out after its program ran, for example while it saves the retained values or while a slow
  device takes its outputs, gives them to no further device. They all went out, and the watchdog faulted the program
  after it.
- A `restart` that someone asks for and that fails is a fault as any other: it is in the log and in the fault counter,
  and `[runtime.fault] policy` decides about the outputs, or the watchdog's action when the restart took too long. The
  program only stopped: the log had nothing, and `safe_halt` made no output safe.
- An error in truST itself that ends the program on a computer follows `[runtime.fault] policy`, as on a device: `halt`,
  the default, keeps the outputs, and `safe_halt` and `restart` make them safe. They always became safe.
- A screen's call of a method on a chip with too little free memory for a copy of the program's variables is refused.
  It ended the program.
- A restart that restores the saved values no longer copies the program's variables meanwhile, for which a chip with a
  large program had no memory.
- A chip that cannot reserve room for a restart now refuses it before any `FB_exit` runs. A rejected
  checkpoint could leave changes made by those calls behind.
