### Changed

- `trust-runtime build`, `validate` and `test` report each source error as `<file>:<line>:<column>:
  <severity>[<code>]: <message>` instead of a byte range, so terminals and editors can open it. A syntax error
  carries its code (`E001`, `E002`, `E106`).

### Fixed

- A syntax error at the end of a file, such as a missing `END_PROGRAM`, lies at the end of the text, and the
  quick fix "Insert missing END_*" writes the keyword after the last line.
- The Web IDE's Tasks panel links each error of a build, validation or test to its file and line, and its
  Problems view counts lines and columns from 1.
