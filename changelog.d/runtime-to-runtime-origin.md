### Fixed

- Runtime Cloud's dispatch and control proxy and `/api/probe` work with a runtime on another computer: every
  request from one runtime to another names it in `Host` and `Origin`, which it refused as `missing Origin
  header`.
