### Security

- `trust-runtime build` and the other tools sign program images with Ed25519 and SLH-DSA together
  when the signing key holds both. The key that the first build creates now holds an Ed25519 key
  and an SLH-DSA-SHA2-128s key, and the build prints its 128 hexadecimal digits for
  `[signing] trusted_keys`. A key file holds an Ed25519 key, alone or with an SLH-DSA key, each in
  PKCS#8 PEM as OpenSSL writes it. A key that an earlier release created keeps signing with Ed25519
  alone, since the tools never change a key file: add an SLH-DSA key to it with
  `openssl genpkey -algorithm SLH-DSA-SHA2-128s` of OpenSSL 3.5 or later, or move it away so that
  the next build creates a new key of both. See "Your Signing Key" in the `device.toml` guide.
- A program signed with both runs only on trust-runtime and chip firmware of this release or later:
  an earlier release refuses it on every device, even one that trusts no key, as `the program's
  signature section is malformed`. Update the runtime and each chip's firmware before you install
  programs that a key of both signed.
- A key file with a PEM boundary out of place, such as an indented or damaged `-----BEGIN` line, is
  refused instead of read as a key of Ed25519 alone, and a build refuses an image whose signature
  does not verify under its key's own public keys, as with a damaged key file, instead of
  reporting the key as trusted.
