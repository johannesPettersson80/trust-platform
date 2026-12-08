### Security

- The setup wizard's server (`trust-runtime setup --mode browser`) reads an apply request's body up to 1 MiB
  and refuses a larger one with 413 before writing anything. It read a body of any size.
