### Added

- A quick fix inserts `OVERRIDE` where a class's or function block's method overrides a base method
  without it, which the IEC rules refuse: the keyword goes before the method's name, after its
  access specifier and `FINAL` or `ABSTRACT` (IEC 61131-3 Ed.3 Table 48).
