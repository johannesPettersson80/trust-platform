### Added

- When the default `local` authentication refuses a browser or program, the refusal, shown by the Web IDE and
  the HMI page, says what to do: open the runtime as `localhost` or `127.0.0.1` with the same port, or set
  `auth = "token"` under `[runtime.web]`. Debian, Ubuntu and Raspberry Pi OS resolve the computer's own name
  to 127.0.1.1, which is refused.
