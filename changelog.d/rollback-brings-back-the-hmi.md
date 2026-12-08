### Fixed

- After a rollback (`POST /api/rollback`), open HMI pages are told that the HMI changed and reload it, and the
  restored HMI's trends keep their values.
