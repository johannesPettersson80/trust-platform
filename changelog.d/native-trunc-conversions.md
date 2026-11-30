### Fixed

- A program that calls `TRUNC_INT`, `TRUNC_DINT` or another `TRUNC_<type>` conversion, or the deprecated
  `REAL_TRUNC_DINT` form, now compiles and truncates toward zero; before, the build refused it with "the standard
  function TRUNC_DINT is not compiled yet". Only the plain `TRUNC` compiled.
