### Fixed

- `POST /api/deploy` and `POST /api/deploy/check` judge the active HMI's bindings last, after the
  deployment's configuration, signature policy, files and program admission, as `program.install`
  does. A deployment that accepted its broken bindings could be refused again for its signature,
  and a deployment refused for its own reason is now answered with that reason in any state of the
  resource, before `resource_not_running` (specification 11, specification 39 §16.4 item 6).
