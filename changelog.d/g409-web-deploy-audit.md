### Fixed

- A deployment or rollback through the web interface (`POST /api/deploy`, `POST /api/rollback`), which the
  browser IDE's Deploy uses, now leaves `deploy` and `rollback` audit records, refused or done, and the HMI
  pages it brings an `hmi.deploy` record. A deployment or installation that accepts broken HMI bindings lists
  them (`accepted_broken_bindings`).
