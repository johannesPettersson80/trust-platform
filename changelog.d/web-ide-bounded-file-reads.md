### Fixed

- The Web IDE refuses a file over its limit without reading it whole, and a named pipe, folder or device at
  once instead of hanging; search passes over such files.

### Security

- A Web IDE request with an unknown or expired session is refused before the IDE looks at a project file;
  opening or saving answered whether a file existed for any token.
