### Fixed

- A value copied into an `ABSTRACT` class or function block is now an error (E202), as CODESYS's C0511 is: an
  assignment into an in-out or a dereferenced reference of the abstract type (`first^ := second^`), and an
  argument for an input of that type. Such a copy took only the part that two derived types share. Rebinding a
  reference, `REF=` and passing an instance to an in-out are unchanged.
