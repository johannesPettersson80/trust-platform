### Fixed

- An array of an `ABSTRACT` class or function block, a structure or union member of one, and a function's or
  method's result or a property's value of one are now errors (E202), as a variable of that type already was.
  An input or in-out parameter may still have the abstract type itself, and a reference or pointer may still
  refer to it.
- A `VAR_EXTERNAL` of an abstract type no longer reports a second error.
