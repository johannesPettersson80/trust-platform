### Fixed

- `ADR`, `REF=`, a `REFERENCE TO` input and the `VAR_IN_OUT` of a function block now take a
  variable of a function or a method and a `VAR_TEMP`, as IEC 61131-3 §6.6.1.4.1 and CODESYS allow.
  Before, such a program built, and its first call of this kind stopped the PLC with "reference
  outlived its activation or instance".
- Such a reference holds while the call runs, also in the calls it makes. A pointer that the
  program keeps longer still stops the scan with that error and never reaches other memory.
- In a release build, a `FOR` loop whose body changes the control variable through `p[i]` or a
  `REFERENCE TO` now sees the change, as a debug build does.
- `ADR` of an element of an array of variable length (`ARRAY[*]`) gives a pointer that reaches the
  caller's whole array through `p[i]`, as for any other array. Before, it reached that one element.
- A socket block of the `Comm` library that is given a `VAR_TEMP` as its buffer reports `NoBuffer`
  instead of stopping the program.

### Changed

- The interface between a compiled program and the runtime is version 10. Build the project again
  with this release before installing it, as with every release.
