### Fixed

- A Structured Text function that calls itself builds in a project with Rust POUs too. The build took its recursion
  for one of Rust code and refused the project with "call each other" (specification 48 RU-18).
