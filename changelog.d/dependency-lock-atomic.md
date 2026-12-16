### Fixed

- The language server writes `trust-lsp.lock` through a temporary file that it renames over the
  lock, as specification 14 says, so that a failed or interrupted write leaves the previous lock as
  it was. It wrote the lock in place, so that a full disk or a stopped language server could leave
  a broken lock, which every later locked resolution, and the build of a project with a `git`
  dependency, refused.
