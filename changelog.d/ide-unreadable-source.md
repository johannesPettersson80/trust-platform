### Fixed

- The Web IDE answers a project file that it cannot read, or whose text is not UTF-8, with HTTP 500 and
  `source file cannot be read: <cause>`, such as `its text is not UTF-8`. It answered 404 `source file not found`, as
  if the file did not exist. A rename refused for such a file names it as `<file>: <error>`.
