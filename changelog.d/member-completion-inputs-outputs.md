### Fixed

- Completion after `.` on a function block instance offers its inputs and outputs (`Timer.` on a `TON` offers
  `IN`, `PT`, `Q`, `ET`), also for blocks of other files and libraries, and keeps offering them while a
  member's name is typed; in-outs and protected members stay out.
- Completion after a namespace's name and `.` offers its declarations from every file, and after a CODESYS
  global variable list's name (`GVL_IO.`) its globals, and then an instance's members (`GVL_IO.gPump.`).
