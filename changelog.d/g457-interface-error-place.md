### Fixed

- **An error about an interface's method or property that a class or function block takes from a base in another file
  is shown at the interface's name in its `IMPLEMENTS` clause, and names the base** (specification 09 §5.3), as in
  "method 'Run' of 'Controller' implementing interface 'IGain' must be PUBLIC or INTERNAL". It was shown at the place
  the member has in its own file, which in the implementing file is unrelated text, such as part of `END_INTERFACE`.
