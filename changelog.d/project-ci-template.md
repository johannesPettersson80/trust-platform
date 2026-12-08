### Fixed

- The project CI template, `.github/workflows/templates/trust-runtime-project-ci.yml`, works in a project's
  own repository: it installs the truST release that `TRUST_VERSION` names, checked against `SHA256SUMS`, runs
  on changes to `src/` and the `.toml` files, and keeps a failing run's JUnit report.
- Tutorial 21 walks through CI for a PLC project with a real run's values and the exit codes 10, 11 and 12.
