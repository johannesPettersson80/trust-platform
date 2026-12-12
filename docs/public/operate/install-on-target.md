# Install On Target

Install `trust-runtime` as a service on Raspberry Pi or another small Linux
target.

## Raspberry Pi Quick Path

The supported public-doc path is: download the latest release, install
`trust-runtime`, install the service unit, reboot, and confirm the Pi
auto-starts the runtime.

## 1. Download The Released Runtime Bundle

Start from the latest GitHub release:

<https://github.com/johannesPettersson80/trust-platform/releases/latest>

For Raspberry Pi and other ARM64 Linux targets, download the Linux ARM64
runtime bundle, `trust-runtime-linux-arm64.tar.gz`. Under a 32-bit Linux, such
as the 32-bit Raspberry Pi OS, download the Linux ARMv7 bundle,
`trust-runtime-linux-armhf.tar.gz`, and use its name in the commands below:
`dpkg --print-architecture` prints `arm64` or `armhf`. The release bundle is
the supported install path.

## 2. Install The Runtime

Copy the downloaded bundle to the target and unpack it:

```bash
mkdir -p /opt/trust/releases/runtime
tar -xzf trust-runtime-linux-arm64.tar.gz -C /opt/trust/releases/runtime
```

Install the runtime binary somewhere stable on `PATH`:

```bash
sudo install -m 0755 /opt/trust/releases/runtime/trust-runtime /usr/local/bin/trust-runtime
sudo install -m 0755 /opt/trust/releases/runtime/trust-bundle-gen /usr/local/bin/trust-bundle-gen
```

## 3. Install Your Project

Create the deployment root and place your project there:

```bash
sudo mkdir -p /opt/trust/current
sudo chown -R "$USER":"$USER" /opt/trust
```

Your deployed project should contain at least:

- `runtime.toml`
- `io.toml`
- `program.tpi` and `deployment-record.bin`

A computer runs only a program image of its own CPU, so build the project on
the target:

```bash
trust-runtime build --project /opt/trust/current
```

The first build installs the compiler toolchain when none is installed.

## 4. Install The systemd Unit

The repo ships a service file at
[`docs/deploy/systemd/trust-runtime.service`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/deploy/systemd/trust-runtime.service).

The unit runs `trust-runtime run --project /opt/trust/current --restart warm`:
it starts the deployed project warm, so that its retained values come back from
its retain file after a power loss, a crash or a restart by systemd. The
project keeps them with `[runtime.retain] mode = "file"`, as every `runtime.toml`
that truST writes does; with `mode = "none"` every start is cold. Its first
start, before any retained values are saved, begins with the declared initial
values.

For `PREEMPT_RT` deployments, use the dedicated template instead:

- [`docs/deploy/systemd/trust-runtime-preempt-rt.service`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/deploy/systemd/trust-runtime-preempt-rt.service)
- [PREEMPT_RT Deployment](preempt-rt.md)

Install it:

```bash
sudo cp docs/deploy/systemd/trust-runtime.service /etc/systemd/system/trust-runtime.service
sudo systemctl daemon-reload
sudo systemctl enable trust-runtime
sudo systemctl start trust-runtime
```

If this target is meant to run under `PREEMPT_RT`, copy the RT template as the
service unit instead of the baseline file and configure `[runtime.realtime]` in
`runtime.toml`.

## 5. Verify Boot And Runtime Health

Confirm the service is up now:

```bash
systemctl status trust-runtime --no-pager
journalctl -u trust-runtime -n 100 --no-pager
```

Then reboot the target and verify it auto-starts again:

```bash
sudo reboot
```

After the host comes back:

```bash
systemctl status trust-runtime --no-pager
```

## Log Location

- systemd journal: `journalctl -u trust-runtime`
- your project/runtime logs, if configured, follow the paths from `runtime.toml`

## Next

- [Lifecycle](lifecycle.md)
- [Supervision](supervision.md)
- [PREEMPT_RT Deployment](preempt-rt.md)
- [Deploy And Rollback](deploy-rollback.md)
