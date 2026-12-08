### Changed

- Under the CODESYS profile `:=` into a `REFERENCE TO` copies a value into the referenced variable, as CODESYS
  does, also from another reference or a function block instance: `ra := rb` and `ra := REF(x)` now write the
  value they name into the variable `ra` names, where they rebound `ra`, and `rFb := fbInstance` copies the
  instance. Use `REF=` to rebind. A `:=` between references to different types, such as a subrange and its
  base type, a derived block, class or structure and its base, or a block and an interface, is now an error
  where it rebound; `REF=` binds them. Every reference under the IEC rules, a `REF_TO` and a reference to a
  variable-length array still rebind.

### Fixed

- Under the CODESYS profile a function block or class instance given to a function's or method's `REFERENCE
  TO` input binds it; the native build refused it.
