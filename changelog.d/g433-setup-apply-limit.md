### Security

- The setup wizard's own server (`trust-runtime setup --mode browser`) reads the body of an apply request up to 1 MiB, as
  the runtime's routes do, and refuses a larger one with HTTP status 413 before it writes anything. It read a body of any
  size, so a client that the wizard admitted could make it hold any amount of memory.
