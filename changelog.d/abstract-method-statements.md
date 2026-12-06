### Fixed

- An `ABSTRACT` method's statements, and a call through `SUPER` or `SUPER^` that reaches an
  `ABSTRACT` method, are errors (`E202`) under both profiles, in a class and in a function block. An
  abstract method has no implementation, so its statements never ran through an instance, and the
  call gave the result's default value (specification 04, section 3, rule 10).
