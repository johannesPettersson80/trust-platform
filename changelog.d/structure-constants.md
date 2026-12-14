### Fixed

- A `CONSTANT` of a structure type, or of an array of structures, now builds: the build refused
  `VAR CONSTANT Limits : Range := (Low := 1.0, High := 9.0); END_VAR` with "expression is not a
  compile-time constant", in a program, a function block, a function, a class and a global
  variable list alike. The constant starts at its initial value, members left out at their own;
  programs read its members as any variable's, and a write to it or a member is refused. Another
  initial value may name it, as `Copy : Range := Limits;`.
