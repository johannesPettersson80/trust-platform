### Added

- A namespace's types, functions, function blocks, programs, classes and interfaces can be declared
  `INTERNAL`, as IEC 61131-3 writes it (`FUNCTION INTERNAL TimeTick : DWORD`, `CLASS INTERNAL B`, `TYPE
  INTERNAL`). Using one outside its namespace, and `INTERNAL` outside any namespace, are errors; `FUNCTION
  INTERNAL` was a syntax error.
