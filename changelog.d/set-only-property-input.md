### Fixed

- A write-only property, one with only a `SET`, can use the value written to it: inside its `SET`,
  the property's name is the value being written, as in CODESYS. It was refused with "property ...
  has no getter" (specification 04, "truST PROPERTY access extension").
- A function block that declares a base's property again with only a `SET` keeps the base's `GET`
  for reads, and one with only a `GET` keeps the base's `SET` for writes; the derived declaration
  hid the inherited accessor.
