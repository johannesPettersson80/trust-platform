### Changed

- The ESP32-C6's firmware hashes a program for its signature check with the compact form of SHA-256 and
  SHA-512, which takes 52 KB less of its flash. Uploads, online changes and starts take the same time.
