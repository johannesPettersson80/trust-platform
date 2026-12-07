### Changed

- `trust-runtime build`, `validate` and `test` report each error of the sources as
  `<file>:<line>:<column>: <severity>[<code>]: <message>` instead of with a byte range such as `(at 15..26)`, so
  that a terminal, an editor and the Web IDE can open its place. A syntax error now carries the code of its kind
  (`E001`, `E002`, `E106`).

### Fixed

- A syntax error found at the end of a file, such as a missing `END_PROGRAM`, lies at the end of the text, in the
  editor and in a build, instead of at the file's first character.
- The editor's quick fix "Insert missing END_*" for a block left open at the end of a file writes the keyword after
  the last line, indented as the line that opens the block, instead of at the top of the file.
- The Web IDE's Tasks panel links each error of a failed build, validation or test to its file and line, the first
  one included, instead of showing "No source links detected."
- The Web IDE's Problems view shows each error at its line and column counted from 1, as the Tasks panel and the
  cursor do, instead of counted from 0 (`at 1:0` for the first column of the second line).
