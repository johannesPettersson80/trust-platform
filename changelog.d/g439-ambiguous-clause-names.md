### Fixed

- A base after `EXTENDS` or an interface after `IMPLEMENTS` that two namespaces of one `USING` directive
  declare is reported as ambiguous, as a variable's type is. It was reported as unresolved, or accepted when
  the file declared the name outside every namespace.
- A type named inside an interface names the type that its namespace's `USING` directives bring in before a
  global type of the same name, as a program there does.
