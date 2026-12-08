### Fixed

- Completion offers nothing inside a comment or a string literal. In VS Code, typing `:` in a comment, such as
  `(* note:`, opened the list of keywords, names and functions that the code around the comment takes, and Ctrl+Space
  opened it in a comment or a string. A pragma written in a comment, such as the attribute of a declaration that is
  commented out, offers nothing either.
