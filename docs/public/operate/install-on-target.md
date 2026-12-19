# Install On Target

Install truST's runtime on a Linux computer, such as a Raspberry Pi, a BeagleBone or an industrial
PC, so that it runs your PLC program as a service and starts again after every power cycle.

The easiest way is from VS Code: truST finds the computer on your network, signs in over SSH and
installs everything, without a terminal on the computer. The command line does the same with
`trust-runtime computer install`. Both install the same thing in the same places, and the same
tools update and remove it later. [Install by hand](#install-by-hand) covers a computer that you
set up yourself.

## What The Computer Needs

- Linux with systemd and an SSH server, on x86-64, 64-bit ARM or 32-bit ARMv7 with the 32
  double-precision registers of VFPv3-D32 (every ARMv7 CPU with NEON has them), and glibc 2.28 or
  newer. [Raspberry Pi And BeagleBone Black](#raspberry-pi-and-beaglebone-black) says what this
  means for those boards.
- A user who may use `sudo`, or the root account.
- 256 MiB free under `/opt`, 64 MiB under `/var` and 128 MiB in the signing-in user's home folder.
- The computer needs no internet connection: your computer gets the runtime package and sends it
  over SSH.

The install checks all of this before it writes anything, and says what is missing.

## Raspberry Pi And BeagleBone Black

- **Raspberry Pi**, from the Pi 2 on: turn SSH on in Raspberry Pi Imager, where you also choose the
  user and its password, or later with `sudo raspi-config`. The install chooses the runtime by
  itself: the 64-bit one for 64-bit Raspberry Pi OS, and the ARMv7 one for the 32-bit edition, also
  where that edition runs on a 64-bit kernel. The ARMv6 Pi 1, Zero and Zero W cannot run truST.
- **BeagleBone Black**: connected to your computer by USB, it has the address `192.168.7.2` on its
  USB network, and the computer list shows it as soon as its SSH server answers there. Its Debian
  image's user is `debian`.

## Install From VS Code

1. In the **truST** side panel, open **Devices & Connections** and click **Search for devices**.
   Find the computer by name and address on the canvas, then choose **Add host**.
   If it is missing, choose **Edit**, then **+** outside the computer frames and **Add computer by address**.
   Include `:<port>` for a nonstandard SSH port.
2. Check that the computer appears beside **This computer**. Adding it
   saves it in this workspace without signing in or installing software. Existing programs appear automatically. To install another,
   choose **Edit**, click the empty **+** inside that computer and choose **Install a runtime**. The installer uses that computer's address.
3. Type the user name on that computer, such as `pi` or `debian`, and a name for the runtime. An
   empty name gives `plc`.
4. At the first connection VS Code shows the computer's host-key fingerprint. Compare it with the
   computer's own, which `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub` prints on it, and choose
   **Trust and sign in**.
5. Type the user's password when VS Code asks for it. truST uses it to sign in and for `sudo` during
   this install only, and keeps it nowhere. It then adds its own key to that user, so that an
   update and a removal sign in without the password. Where that user's `sudo` asks for a
   password, they still ask for it, for `sudo` only.

A notification shows each step: connecting, signing in, checking the computer, getting and sending
the package, installing, starting the service and waiting for the runtime to answer. An install
cannot be cancelled once it runs, because a stopped install would leave the computer half changed.

The runtime appears inside the computer you selected. To install another runtime there,
use the next empty **+** inside that computer and give the new runtime a different name. To connect a runtime that already
exists, choose **Edit**, click **+** inside the computer and choose **Connect existing runtime**.
The Command Palette also offers **truST: Install truST on a Computer over SSH…**. VS Code keeps the runtime's control token in its secret storage and trusts the runtime's
certificate, so the first connection has no warning.

To run your program there, choose the runtime as the target in the truST side panel, connect, and
press **Download**. VS Code builds the project for the computer's CPU and installs it. Press
**Start** to run it and **Debug** to attach when debugging is enabled in the project.

## Install From The Command Line

```bash
trust-runtime computer install --ssh debian@192.168.7.2
```

The command shows each step, asks you to confirm the computer's host key and asks for the password
when no key works. It ends with the runtime's control endpoint, its certificate's SHA-256 sum and
its control token:

```text
The runtime plc runs truST 0.46.0 on 192.168.7.2.
  endpoint     tls://192.168.7.2:9901
  certificate  <64 hexadecimal digits>
  token        <token>
The token is shown only now: keep it where you keep passwords. Reach the runtime with
  trust-runtime ctl --endpoint tls://192.168.7.2:9901 --token <token> status
```

`--name <runtime>` names the runtime, `--key <file>` signs in with a key file, and
`--from <package>` installs a package that you downloaded before, with the release's `SHA256SUMS`
beside it, for a computer of yours without the internet. A second runtime on the same computer needs
a name of its own; it gets the next free ports.

Build your project for the computer's CPU (`x86_64`, `aarch64` or `armv7`) and install it:

```bash
trust-runtime build --project ./my-plc --target armv7
trust-runtime ctl --endpoint tls://192.168.7.2:9901 --token <token> \
  install ./my-plc/build/install.armv7-unknown-linux-gnueabihf.bin --restart cold
```

The program brings the project's configuration with it, such as its resource, tasks, I/O drivers,
retain mode, control mode and debug switch, while the computer keeps its own endpoint, token,
certificate and web address. The configuration takes effect when the program starts, so a project
with `mode = "debug"` can be debugged at once, although the install set the runtime up in
production mode.
[`trust-runtime computer`](../reference/cli/trust-runtime.md#computer) lists every option.

## Update And Remove

**truST: Update truST on a Computer over SSH…** and `trust-runtime computer update --ssh <user>@<computer>`
switch every runtime of the computer to the release of your tools. Each runtime that ran is
stopped, switched and started again, and keeps its project and its retained values. When a runtime
does not answer on the new release, the computer goes back to the previous one, and the update
says why. The newest release and the one before it stay on the computer.

A program runs only on the release that built it, so after the update each runtime with a program
waits in Stopped and says *no installed program: … rebuild the project with this release's
toolchain*. Download each project again with the new tools: in the truST side panel press
**Download** and then **Start**, or install it from the command line with `--restart warm`:

```bash
trust-runtime build --project ./my-plc --target armv7
trust-runtime ctl --endpoint tls://192.168.7.2:9901 --token <token> \
  install ./my-plc/build/install.armv7-unknown-linux-gnueabihf.bin --restart warm
```

The program then starts with the values it retained before the update, as an updated CODESYS or
TwinCAT runtime starts the application that you download to it again.

**truST: Remove truST from a Computer over SSH…** and `trust-runtime computer remove --ssh <user>@<computer>`
stop the runtimes and remove their services and truST's releases. The projects and their retained
values stay in `/var/opt/trust`, unless you choose **Remove truST and its projects**
(`--delete-projects`).

## What The Install Puts On The Computer

| Path | What it is |
| --- | --- |
| `/opt/trust/releases/<version>/` | the runtime package of that release |
| `/usr/local/bin/trust-runtime` | a link to the current release's `trust-runtime` |
| `/var/opt/trust/<runtime>/` | the runtime's project: `runtime.toml`, `io.toml`, its certificate, and later its program and retained values |
| `trust-runtime@<runtime>.service` | the runtime's service, run as the system user `trust` and started at boot |

The first runtime's control endpoint is `tls://<computer>:9901` and its web interface is on port
`8080`; a further runtime takes the next free port of each. A computer that you named by its IPv6
address gets a runtime that listens on IPv6, at `tls://[<address>]:9901`. The install changes no firewall: open
those ports where a firewall runs. The runtime runs without a program until you install one.

Its journal is `journalctl -u trust-runtime@plc`, with your runtime's name.

## Install By Hand

A computer that you set up yourself runs the release's runtime bundle with the systemd unit that
the bundle carries. The install over SSH does not manage such a computer: it refuses one whose
`/usr/local/bin/trust-runtime` it did not put there. To change over, stop and disable the service
(`sudo systemctl disable --now trust-runtime`) and delete `/usr/local/bin/trust-runtime` first.

### 1. Download The Released Runtime Bundle

Start from the latest GitHub release:

<https://github.com/johannesPettersson80/trust-platform/releases/latest>

For a Raspberry Pi and other 64-bit ARM Linux computers, download the Linux ARM64 runtime bundle,
`trust-runtime-linux-arm64.tar.gz`. Under a 32-bit Linux, such as the 32-bit Raspberry Pi OS,
download the Linux ARMv7 bundle, `trust-runtime-linux-armhf.tar.gz`, and use its name in the
commands below: `dpkg --print-architecture` prints `arm64` or `armhf`.

### 2. Install The Runtime

Copy the bundle to the computer, unpack it and put the binaries on `PATH`:

```bash
sudo mkdir -p /opt/trust/releases/runtime
sudo tar -xzf trust-runtime-linux-arm64.tar.gz -C /opt/trust/releases/runtime
sudo install -m 0755 /opt/trust/releases/runtime/trust-runtime /usr/local/bin/trust-runtime
sudo install -m 0755 /opt/trust/releases/runtime/trust-bundle-gen /usr/local/bin/trust-bundle-gen
```

### 3. Install Your Project

Create the deployment root, give it to your user and place your project there:

```bash
sudo mkdir -p /opt/trust/current
sudo chown -R "$USER":"$USER" /opt/trust/current
```

Your deployed project should contain at least:

- `runtime.toml`
- `io.toml`
- `program.tpi` and `deployment-record.bin`

A computer runs only a program image of its own CPU. Build it on your own computer with
`trust-runtime build --target` and copy the project over, or build it on the computer:

```bash
trust-runtime build --project /opt/trust/current
```

The first build on the computer installs the compiler toolchain when none is installed.

### 4. Install The systemd Unit

The repo ships a service file at
[`docs/deploy/systemd/trust-runtime.service`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/deploy/systemd/trust-runtime.service),
which the bundle carries too.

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
sudo cp /opt/trust/releases/runtime/trust-runtime.service /etc/systemd/system/trust-runtime.service
sudo systemctl daemon-reload
sudo systemctl enable trust-runtime
sudo systemctl start trust-runtime
```

If this computer is meant to run under `PREEMPT_RT`, copy the RT template as the
service unit instead of the baseline file and configure `[runtime.realtime]` in
`runtime.toml`.

### 5. Verify Boot And Runtime Health

Confirm the service is up now:

```bash
systemctl status trust-runtime --no-pager
journalctl -u trust-runtime -n 100 --no-pager
```

Then reboot the computer and verify it auto-starts again:

```bash
sudo reboot
```

After the computer comes back:

```bash
systemctl status trust-runtime --no-pager
```

## Next

- [Lifecycle](lifecycle.md)
- [Supervision](supervision.md)
- [PREEMPT_RT Deployment](preempt-rt.md)
- [Deploy And Rollback](deploy-rollback.md)
