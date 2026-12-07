### Fixed

- The Web IDE checks a project file before it opens it. A file over the IDE's file limit is refused without being read
  whole first, and a named pipe, a folder or a device is refused at once instead of holding the request until a writer
  comes. Workspace search passes over the files that the IDE does not open, and a write to such a file changes nothing.

### Security

- A Web IDE request whose session is unknown or expired is refused before the IDE looks at a project file. Opening or
  saving a file answered a request with any session token whether the file existed and whether it was over the file
  limit.
