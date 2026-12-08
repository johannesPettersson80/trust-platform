### Fixed

- Debugging in VS Code on Windows holds at breakpoints and shows frames and variables: the simulator's TCP
  port required a token that the launch did not give, so it refused every request. The language server now
  names a loopback port and a new token per workspace.
