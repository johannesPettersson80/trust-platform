### Security

- The Web IDE's create, rename, move and delete of a file check the session before they look at
  the file, as opening and saving one do, so that a request without a valid session learns nothing
  of the project's files: it answered "target path already exists" or "source path not found"
  before. A rename makes the folders of its destination only for an Editor; it made them before it
  checked the session and its role.
