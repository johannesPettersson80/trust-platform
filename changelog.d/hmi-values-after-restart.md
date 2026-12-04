### Fixed

- After the program was stopped and started again, the runtime's web HMI at `/hmi` got no values from it: it kept
  showing the last values of the program that stopped, marked stale, or `?` where it had none, until the runtime's
  process was started again. This followed `trust-runtime ctl shutdown` and `ctl restart`, and every deployment that
  stops the program, such as the browser IDE's Deploy. The program that the runtime loads anew now serves the HMI's
  screens as the program before it did, also after a start that failed.
