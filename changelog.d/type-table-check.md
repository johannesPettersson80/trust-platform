### Changed

- A runtime checks a program image's type table whole before it runs the program: every type's name, members, elements and
  base. A damaged table was found only when a tool read the damaged type.

### Fixed

- A function block that extends more than 32 others in a row is found as each of them, by the debugger and by
  `Comm.Link`: the search ended after 32.
