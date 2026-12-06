### Fixed

- After a rollback of the project (`POST /api/rollback`), the open HMI pages are told that the HMI changed, and the runtime keeps the values that the trends of the restored HMI show. The rollback already brought back the HMI that ran with the earlier deployment, but open pages kept the newer one without a reload prompt.
