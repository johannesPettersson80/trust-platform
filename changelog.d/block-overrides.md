### Changed

- Under the IEC rules a function block's method that overrides a base block's method says
  `OVERRIDE` (`METHOD PUBLIC OVERRIDE Measure : INT`), as a class's method does and IEC 61131-3
  requires. A project that overrode by the name alone gets an error at each such method until the
  method says `OVERRIDE`. The CODESYS profiles (`vendor_profile` `codesys`, `beckhoff` or
  `twincat`) keep the override by name, as CODESYS has no such keyword
  (`docs/IEC_DEVIATIONS.md` DEV-064).

### Fixed

- A function block now gets the checks of a class's inheritance (specification 04, rule 10 of
  section 3). An override keeps its base method's inputs, result and access specifier, and these
  are errors: `OVERRIDE` on a method that overrides none, an override of a `FINAL` method, a
  `FINAL` function block extended, an `ABSTRACT` method in a block that is not `ABSTRACT` or with
  `OVERRIDE`, an inherited `ABSTRACT` method that a block which is not `ABSTRACT` leaves out, and
  an `ABSTRACT` function block instantiated. Before, each of them compiled.
- The OSCAT OOP examples and the OOP guide write `OVERRIDE` on their blocks' overrides, and the
  guide names `VendorDriveAdapter` as the adapter example's base.
