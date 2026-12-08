### Security

- The browser setup wizard (`trust-runtime setup --mode browser`) refuses requests from other sites' pages:
  any page open while the wizard ran could apply setup with a form post, writing `runtime.toml` and
  `src/config.st` and removing `io.toml` in a folder it named. With local access it admits only requests that
  name the computer as `localhost` or a loopback address.
