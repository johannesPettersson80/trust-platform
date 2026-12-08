### Security

- `trust-runtime build` and the other tools sign program images with Ed25519 and SLH-DSA together when the
  signing key holds both. A first build now creates a key of both and prints its 128 hexadecimal digits for
  `[signing] trusted_keys`. A key of an earlier release keeps signing with Ed25519 alone: add an SLH-DSA key
  with `openssl genpkey -algorithm SLH-DSA-SHA2-128s` (OpenSSL 3.5 or later), or move it away for a new one.
  See "Your Signing Key" in the `device.toml` guide.
- A program signed with both runs only on runtimes and chip firmware of this release or later; update every
  runtime and chip before installing one.
- A key file with a misplaced PEM boundary is refused, and a build refuses an image whose signature does not
  verify under its key's own public keys.
