# truST Runtime Installation

This bundle holds `trust-runtime`, the runtime and its command line, `trust-dev`, for tests, docs
and agent workflows, and `trust-bundle-gen`. A Linux bundle holds the systemd unit
`trust-runtime.service` too.

The full guide is Install On Target:
<https://johannespettersson80.github.io/trust-platform/operate/install-on-target/>

## Linux Computer, Over SSH (Recommended)

In VS Code, open **truST → Devices & Connections → Search for devices**. Select the Linux
computer, such as a Raspberry Pi, BeagleBone or industrial PC, and choose **Add host**.
Existing programs appear automatically. To install another, choose **Edit**, click
**+** inside that computer and choose **Install a runtime**.

You can also run this bundle's command on your own computer.

```
trust-runtime computer install --ssh <user>@<computer>
```

It checks the computer, sends it the runtime package of this release, installs it in `/opt/trust`
and starts the runtime as the service `trust-runtime@plc`, with its control endpoint
`tls://<computer>:9901`. `trust-runtime computer update` and `trust-runtime computer remove` update
and remove it later. A computer without the internet needs nothing more: your computer sends the
package. When your computer has no internet either, download the package and the release's
`SHA256SUMS` beforehand and add `--from trust-runtime-<platform>.tar.gz`.

## Linux Computer, By Hand

On the computer, unpack this bundle and put the binaries on `PATH`:

```
sudo mkdir -p /opt/trust/releases/runtime
sudo tar -xzf trust-runtime-<platform>.tar.gz -C /opt/trust/releases/runtime
sudo install -m 0755 /opt/trust/releases/runtime/trust-runtime /usr/local/bin/trust-runtime
sudo install -m 0755 /opt/trust/releases/runtime/trust-bundle-gen /usr/local/bin/trust-bundle-gen
```

Then place your project in `/opt/trust/current` and install the bundle's `trust-runtime.service`,
as "Install By Hand" in the guide shows. A computer set up by hand is not managed by
`trust-runtime computer`, which refuses to install over a `trust-runtime` it did not put there.

## macOS And Windows

Copy `trust-runtime` and `trust-dev` (`trust-runtime.exe` and `trust-dev.exe` on Windows) into a
folder on your `PATH`. The VS Code extension carries its own copies.

## Next Steps

- Build your project folder: `trust-runtime build --project /path/to/project`, with
  `--target x86_64|aarch64|armv7` for a computer of another CPU
- Install it on a runtime: `trust-runtime ctl --endpoint <endpoint> --token <token> install
  /path/to/project/build/install.<triple>.bin --restart cold`
- Start a runtime by hand: `trust-runtime run --project /opt/trust/current` (the service unit adds
  `--restart warm`, so that retained values come back from the retain file after a power loss)
