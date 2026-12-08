### Fixed

- HMI binding checks read the program that will run. A program deployment through `POST /api/deploy` checks
  the HMI against the image it brings, where it compiled only the sources that came with it, so an image alone
  was not checked and sources using a library were refused. An HMI deployment checks against the running
  program's image, not the project folder's sources. While the program is stopped, HMI deployments, program
  deployments and `ctl install` check against the installed program that the next start runs.
- A program deployment is refused only for the bindings that the new program breaks, not for problems that the
  HMI already has, and an HMI that cannot be read refuses it.
- The HMI Builder's binding check and `trust-runtime hmi check` take a configuration's program instance,
  `PROGRAM Plant WITH Fast : Main;`, as an instance of `Main`, as the runtime does.
