### Fixed

- Inside the `SET` of a write-only property, the property's name is the value being written, as in CODESYS; it
  was refused with "property ... has no getter".
- A function block that declares a base's property again with only a `SET` keeps the base's `GET` for reads,
  and the reverse.
