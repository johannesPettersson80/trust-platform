### Fixed

- A base after `EXTENDS`, or an interface after `IMPLEMENTS`, whose name two namespaces of one `USING` directive both
  declare is reported as ambiguous ("ambiguous type reference to 'Base'; qualify the name"), as a variable's type is.
  It was reported as a name that cannot be resolved, and when the file also declared the name outside every namespace,
  the declaration was accepted without an error.
- A type named inside an interface, such as a method's parameter type, now names the type that the `USING` directives
  of the interface's namespace bring in before a global type of the same name, as a type named in a program there does.
  It named the global type, so a call that passed the type the directive brings in was refused ("expected 'Item' for
  parameter 'x'").
