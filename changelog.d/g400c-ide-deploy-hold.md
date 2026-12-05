### Changed

- **The web IDE's Deploy holds the runtime from before the stop until the new program starts**, so that no other
  client installs, rolls back or starts a program on it in the middle of the deployment (specification 11, "Unified
  Web IDE deploy contract", step 4). While another client deploys to the runtime, Deploy ends before anything is
  stopped with "another client is deploying to this runtime: try again when its deployment has ended", and the
  runtime keeps running its program. A deployment that ends early gives the hold back, so the next one can start at
  once. A runtime of an earlier release, which cannot hold a deployment, is named so in the task's output and
  deployed to as before.
