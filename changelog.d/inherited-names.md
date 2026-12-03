### Fixed

- A derived function block that declares a variable named like a variable of its base chain, in any
  variable section, or a method or property named like one, is an error, as it already was for a class
  (IEC 61131-3 §6.6.5.5.5 and §6.6.7.2.9; specification 04). A class or function block also may not
  declare a property named like an inherited variable, nor a variable named like an inherited property,
  and an `INTERNAL` variable of a base in another namespace reserves its name too. A `PRIVATE` variable
  of the base chain leaves its name free. Under a CODESYS `vendor_profile` a derived block may still name
  a variable like a base's `VAR_TEMP` variable, as CODESYS allows (`docs/IEC_DEVIATIONS.md` DEV-050).
