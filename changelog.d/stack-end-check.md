### Added

- The runtime checks after every call of a program, and of its library code, that the call kept clear of the
  end of its stack. A call that did not faults the program, "the program used more stack than the device
  gives it" (`runtime_stack_overflow`), and the fault policy decides what follows. The build still works out
  each program's stack and the device still refuses one that needs too much; this is the second line of
  defence that specification 44 §8.5 asks for. A chip had none.
