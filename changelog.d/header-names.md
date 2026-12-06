### Fixed

- A class, function block or interface whose base or interface is named through a `USING` directive
  of its own file now keeps that base in every file of the project. Before, another file that extended
  or used it lost the base, and a valid program got "undefined identifier" and "no member" errors for
  every inherited member.
- A base or interface named through the type's own `USING`, written after its name
  (`CLASS Middle USING Lib; EXTENDS Base`), is now found; before, even the type's own file reported
  "cannot resolve type".
- A member named like the base, such as `VAR Base : INT; END_VAR` in `CLASS Derived EXTENDS Base`, no
  longer hides the base, and a member named like an interface no longer hides that interface. Before,
  such a class could leave out a method its interface requires without an error (specification 04,
  rule 8 of "USING Directive").
