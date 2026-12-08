### Fixed

- Under the CODESYS profile a `REFERENCE TO` input given a variable binds to it, as CODESYS binds it, so
  `riInput := 42;` in the block writes 42 into the variable; the first call stopped with a null reference. An
  argument that names no variable, a constant or a variable of another type is an error.
