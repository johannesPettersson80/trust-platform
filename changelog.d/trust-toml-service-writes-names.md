### Added

- In VS Code, each variable that a service may write, a text of its `writes` in `trust.toml`, links to the
  variable's declaration: hover shows the declaration, Go to Definition opens it, and a rename in the program
  renames the text. A text with which the build would refuse the project is underlined as an error with the
  build's reason: a name that names nothing, a constant, an instance, a value that a service's write cannot give
  as one value (a structure, a union, an array, a reference, a pointer or an interface), and a variable that the
  service, or a service before it, gives already, also by another spelling or by another path into a
  `STRUCT OVERLAP` that reaches the same storage with the same type, through a member, a structure's field
  or an array's element (specification 25 §12.6).
