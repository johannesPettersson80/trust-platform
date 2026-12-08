### Fixed

- Tutorial 14 (deploy and roll back) runs the runtime on the store's `current` link, so a stop and a cold
  restart load the revision that a deploy or rollback chose.
