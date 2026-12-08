### Fixed

- A derived function block that declares a variable, method or property named like one of its base chain is an
  error, as IEC 61131-3 requires; truST checked this for classes only. A property named like an inherited
  variable and the reverse are errors, an `INTERNAL` variable of a base in another namespace reserves its
  name, and a class's method or property named like a base's `PRIVATE` variable is an error. Under a CODESYS
  `vendor_profile` a derived block may still reuse a base's `VAR_TEMP` name (DEV-063).
