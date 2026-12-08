### Fixed

- A POU of a namespace declared by a qualified name, such as `NAMESPACE Lab.Timers.Fine`, now has its full
  name in the running program, as IEC 61131-3 gives it. A function block there could not be built, and a
  global POU of the same name failed the build as a duplicate.
