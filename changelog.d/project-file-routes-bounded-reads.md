### Security

- The source route `/api/source`, the setup and I/O configuration reads, and the standalone IDE's configuration and
  source routes read a project file as the Web IDE does: a regular file of at most 256 KiB, checked before it opens, so
  a named pipe no longer holds the request. They follow no symbolic link, and a source save through a folder link under
  `src` no longer writes outside the project. A refusal names the file and the reason, and a save of a text over the
  limit is refused.
