### Fixed

- An `ABSTRACT` method's statements, and a call through `SUPER` that reaches an `ABSTRACT` method, are errors
  (E202) under both profiles. Such a call gave the result's default value.
