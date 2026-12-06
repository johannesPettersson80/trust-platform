### Fixed

- A value copied into an `ABSTRACT` class or function block is now an error (E202), as CODESYS's
  C0511 is: an assignment into an in-out of the abstract type or into a dereferenced reference to
  it (`first^ := second^`), and an argument for an input of the abstract type, which holds a copy
  of its value. Such a variable names an instance of a derived type, and two of them may be of
  different types, so the copy took only the part they share. Rebinding a reference, `REF=` and
  passing an instance to an in-out copy nothing and are unchanged; an input that must take an
  instance of a derived type is declared `VAR_IN_OUT` or as a reference.
