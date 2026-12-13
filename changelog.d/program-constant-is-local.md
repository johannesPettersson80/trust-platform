### Fixed

- A program's own `VAR CONSTANT` or `VAR_STAT CONSTANT` is now local to the program, as IEC
  61131-3 §6.5.2.2 says. Before, it counted as a global: a program constant with the name of a global
  constant was refused with `duplicate global declaration`, and a `VAR_EXTERNAL` could find a
  program's local constant. The program now reads its own constant, and only a `VAR_GLOBAL`
  declares a global.
