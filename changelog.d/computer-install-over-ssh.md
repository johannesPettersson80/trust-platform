### Added

- `trust-runtime computer install --ssh <user>@<computer>` installs a truST runtime on a Linux
  computer over SSH, such as a BeagleBone or a Raspberry Pi: it checks the computer, sends the
  runtime package of the release (or the file that `--from` names), starts the runtime as a service
  that starts at boot, and prints the runtime's `tls://` endpoint, certificate sum and control token.
  The computer's host key is confirmed at the first connection, and truST's own key signs in after
  the first password. The install records the certificate in truST's known runtimes, so that
  `trust-runtime ctl --endpoint tls://…` trusts it without `--cert-sha256`. `computer update`
  switches every runtime of the computer to the tools' release and goes back when a runtime does not
  answer; a program runs only on the release that built it, so the update ends by saying to build
  each project with the new release and download it again, and until then each runtime waits in
  Stopped and keeps its retained values. `computer remove` removes truST and keeps the projects
  unless `--delete-projects` is given. Each release is installed as root's, whoever packed it. With
  `--json` each step is a JSON line, for VS Code (specification 34 TARGET-11). A computer that you
  name by its IPv6 address gets a runtime that listens on its IPv6 addresses.
