### Fixed

- A deployment and a rollback through the runtime's web interface (`POST /api/deploy`, `POST /api/rollback`), which the
  browser IDE's **Deploy** uses, left no audit record, and the HMI pages that a deployment brought were activated
  without the HMI's record. Both now go to the audit log, refused or done, as `deploy` and `rollback` records with who
  made them, the outcome, the reason of a refusal and what they changed, and the pages as an `hmi.deploy` record. A
  deployment or an installation (`trust-runtime ctl install --accept-broken-bindings`) that accepts broken HMI bindings
  lists them in its record (`accepted_broken_bindings`).
