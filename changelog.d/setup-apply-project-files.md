### Fixed

- The web interface's setup (`POST /api/setup/apply`) refuses a symbolic link or a named pipe at `runtime.toml`,
  `.gitignore` or `io.toml` of the project folder that it sets up, with the file's name and the reason, before it
  writes anything, and replaces each file whole through a temporary file. It wrote each file in place, through a
  symbolic link into the file that the link leads to, and waited in a named pipe until another process opened it.
  Selecting system I/O, in the setup and in an I/O save, also removes an `io.toml` link that leads nowhere.
