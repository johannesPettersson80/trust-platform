### Changed

- Under the IEC rules a function block's method that overrides a base method says `OVERRIDE`, as a class's
  method does; a project that overrode by name alone gets an error until it does. The CODESYS profiles
  (`codesys`, `beckhoff`, `twincat`) keep the override by name (DEV-064).

### Fixed

- A function block gets a class's inheritance checks: an override keeps its base method's signature and
  access, and these are errors: `OVERRIDE` without a base method, an override of a `FINAL` method, an extended
  `FINAL` block, a misplaced `ABSTRACT` method, an inherited `ABSTRACT` method left unimplemented, and an
  instance of an `ABSTRACT` block. The OSCAT OOP examples and the OOP guide write `OVERRIDE`.
