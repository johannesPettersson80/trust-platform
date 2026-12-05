### Fixed

- A base after `EXTENDS`, or an interface after `IMPLEMENTS`, whose name two namespaces of one `USING` directive both
  declare is reported as ambiguous ("ambiguous type reference to 'Base'; qualify the name"), as a variable's type is.
  It was reported as a name that cannot be resolved, and when the file also declared the name outside every namespace,
  the declaration was accepted without an error.
