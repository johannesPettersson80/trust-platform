### Changed

- The released programs for Linux and macOS are smaller. `trust-runtime` for 64-bit ARM Linux takes about 65 MB in
  place of 82 MB, and the language server, the debug adapter, `trust-dev` and Control Studio's service for it lose a
  fifth of their size. They no longer carry the names of their functions, which only a backtrace shows; a panic's
  message still names its file and line. Windows programs never carried them (specification 52 RC-64).
- The web IDE, the ADS setup page and the HMI load faster over a slow network: the runtime sends their scripts and style
  sheets compressed to a browser that takes them so, as all do. The web IDE's editor is 1.1 MB in place of 4.4 MB.
