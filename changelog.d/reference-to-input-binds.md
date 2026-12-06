### Fixed

- Under the CODESYS profile a `REFERENCE TO` input given a variable binds to it, as CODESYS binds
  it: `fbDoIt(riInput := iValue)` with `riInput := 42;` in the block writes 42 into `iValue`. The
  assignment in the block was refused ("cannot assign to input parameter"), and the argument
  wrote through the input's unbound reference instead of binding it, so the first call stopped
  with a null reference, and a function's input failed the build. An argument that names no
  variable, a constant or a variable of another type is now an error (specification 06 §3.1).
