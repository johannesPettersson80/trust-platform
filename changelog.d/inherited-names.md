### Fixed

- A derived function block that declares a variable named like a variable of its base chain, in any
  variable section and whatever that variable's access specifier, or a method or property named like
  one, is an error, as IEC 61131-3 §6.6.7.2.9 says ("The names of the variables in the base and the
  derived function blocks shall be unique"); truST checked these names for classes only. A class or
  function block also may not declare a property named like an inherited variable, nor a variable named
  like an inherited property, and an `INTERNAL` variable of a base in another namespace reserves its
  name. A class's method or property named like a `PRIVATE` variable of its base chain is an error too
  (§6.6.5.5.5 item 2); only a derived class's variable may take that name. Under a CODESYS
  `vendor_profile` a derived block may still name a variable like a base's `VAR_TEMP` variable, as
  CODESYS allows (`docs/IEC_DEVIATIONS.md` DEV-063).
