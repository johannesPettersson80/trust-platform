### Added

- **Devices & Connections is new.** One canvas shows the computers and chips of a machine, the runtimes on them, and the
  devices, servers and other systems that they talk to, each with its state in plain words. A panel says what a problem
  means, what to check, and has the button that helps. The canvas and the list show the same things
  (specification 25 §5).
- **Search for devices** looks for everything at once, on the network and on USB, with one click. What it finds waits under
  the canvas until you choose **Add**. Runtimes that announce themselves and chips that you plug in appear by themselves.
- **Edit** shows a plus wherever something can be added: a computer, a chip or a runtime on the canvas, a runtime in a
  computer, a device at a runtime. A form asks only what truST cannot know.
- Every setting of the project's files can be changed on the canvas, found by its name or its key, with **Undo**. A save writes
  only what you changed and keeps comments and order.
- Install truST on an ESP32-C6 from the canvas, with a name and a Wi-Fi network. The VS Code extension and the runtime packages
  carry the chip's firmware. `trust-runtime firmware install` needs no folder any more, and takes `--name`, `--wifi` and
  `--json`.
- Change a chip's settings on the canvas. It asks before it restarts the chip.
- Add Siemens S7, EtherNet/IP, CAN, analog, PWM and counter devices from the canvas, and choose the variables of OPC UA,
  TwinCAT, S7 and EtherNet/IP controllers. For a TwinCAT controller that does not know your computer yet, truST creates the
  route.
- See what a TCP or UDP block sent and received, save it for Wireshark, and diagnose its connection step by step.
- The runtime of the open project appears on the canvas by itself, also when you started it in a terminal.
- The Simulator runs the project's OPC UA, TwinCAT, S7 and EtherNet/IP connections.

### Changed

- A lost device reads the same for every protocol: whether it refuses the connection, does not answer, cannot be reached or
  hung up, and what to check. When a device stops the program, truST names the device.
- A runtime that cannot start says why: the port that is taken, with a free one to use, or the line of the program that has the
  error.
- **truST: Install truST on a Computer over SSH…** opens the canvas, where each step shows on the computer. The commands to
  update and to remove truST ask for the computer's address.
- A simulated plant is added with the plus at its runtime. Dragging it from a list is gone.
- Adding, changing or removing a device keeps the list of allowed addresses in `[runtime.sockets]` in step.
- A new OPC UA server asks for a login unless you turn that off.

### Fixed

- Simulated Counter and Random inputs use PLC time. Loopback Hold last keeps the sampled outputs between updates. Bit limits
  preserve adjacent inputs.
- A saved change of a connection keeps register mappings, service settings and comments.
- A controller that refuses a login shows **Login required** and asks for its token there.
- After Start or Stop the canvas and the controller bar show the same confirmed state.
- A runtime whose picture is too large to read stays on the canvas with its state.
- Several runtimes behind forwarded ports stay with their own computer.
