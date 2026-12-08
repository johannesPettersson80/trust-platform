### Fixed

- A class, function block or interface whose base or interface is named through its own file's `USING`
  directive keeps that base in every file of the project; another file lost it and reported every inherited
  member as undefined. A base named through the type's own `USING` written after its name (`CLASS Middle USING
  Lib; EXTENDS Base`) is found too.
- A member named like the base or like an interface no longer hides it, so a class can no longer leave out a
  method that its interface requires without an error.
