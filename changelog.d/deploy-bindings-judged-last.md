### Fixed

- `POST /api/deploy` and `POST /api/deploy/check` judge the HMI's bindings last, after the configuration,
  signature policy, files and program admission, as `program.install` does, so a refusal gives its own reason
  in any state of the resource.
