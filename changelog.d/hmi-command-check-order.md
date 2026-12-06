### Fixed

- `trust-runtime hmi check` and the HMI Builder now refuse an HMI method command that has several
  faults for the same first fault as a deployment to the runtime. A method that takes a function
  block instance and returns `REAL`, for example, is refused because HMI methods accept only input
  parameters, where the check said first that the method must return `BOOL`.
