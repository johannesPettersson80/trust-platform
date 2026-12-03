### Added

- When the runtime's default `local` authentication refuses a browser or program, the refusal says
  what to do, and the Web IDE and the HMI page show it: open the runtime on its own computer as
  `localhost` or `127.0.0.1` with the same port, or set `auth = "token"` under `[runtime.web]` to
  open it under another name or from another computer (specification 11). Debian, Ubuntu and
  Raspberry Pi OS resolve the computer's own name to 127.0.1.1, so a browser on the runtime's
  computer that opens it by that name is refused, and it used to see only `unauthorized`.
