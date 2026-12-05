### Fixed

- A program installed into a program store, with `trust-runtime ctl install` or a deployment
  through `POST /api/deploy` to a runtime started on the store's `current` link, keeps the HMI
  that the runtime serves. Before, the new bundle had no `hmi/` folder, so the runtime served no
  HMI from the moment the install moved `current`, and the deployed HMI was lost when the next
  install removed the old bundle.
