### Fixed

- A formal parameter name in a call, `IN` in `Timer(IN := Start)` or `Q` in `Timer(Q => Done)`, names the
  called parameter in the editor: hover, go to definition, find references and rename reach it. A rename
  changed only the declaration, leaving each call naming a parameter that no longer existed.
