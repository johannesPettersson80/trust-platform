### Changed

- Under the CODESYS profile `:=` into a `REFERENCE TO` copies a value into the variable the
  reference names, as CODESYS does, also when the value is another reference or a function block
  instance: `ra := rb` and `ra := REF(x)` write the value they name into the variable `ra` names,
  where they rebound `ra`, and `rFb := fbInstance` copies the instance, where it bound the
  reference to it. Use `REF=` to rebind a reference. The two references must name values of one
  type, as CODESYS checks that their base types match: a reference to a subrange and one to its
  base type, a reference to a derived block, class or structure given to a reference to its base,
  and a reference to a block given to a reference to an interface are now errors where they
  rebound; `REF=` binds them. A `REF_TO`, a `REFERENCE TO` an array of variable length, and every
  reference under the IEC rules still rebind (specification 06 §2, rule 5).

### Fixed

- Under the CODESYS profile a function block or class instance given to a function's or a method's
  `REFERENCE TO` input binds the input to that instance, as it binds a function block's input; the
  native build refused it (specification 06 §3.1).
