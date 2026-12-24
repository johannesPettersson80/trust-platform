### Added

- **Devices & Connections is new.** One canvas shows the computers and chips of a machine, each as a frame with its runtimes
  in it, and the devices, servers and other systems that they talk to, each with its state in plain words. A runtime has one
  line for each protocol to a device, or to the group that holds its devices of that protocol. A device that several runtimes
  use is one card, and the pins and the other I/O of a board stand inside the card of their runtime. A panel says what a
  problem means, what to check, and has the button that helps. The canvas and the list show the same things (specification 25
  §5).
- **Add runtime** stands on every computer. This computer and a computer with Linux get as many runtimes as you add, and truST
  installs itself there over SSH. A runtime keeps the name that you give it, also after a **Download**. One of this computer has
  a small program of its own, and **Open program** opens it. `trust-runtime fleet runtime add` gives the new project a
  `trust-lsp.toml`, so that the editor checks it apart from the project around it.
- **A device goes to the runtime where you add it**, whatever the run target is. The project remembers the runtimes elsewhere
  that got its program, or a device, from here, and which devices came with the program (`[[runtimes]]` in
  `.trust-runtime/devices.toml`).
- **One window adds everything**: a runtime on this computer or on another device, a device, a server for other systems, or a
  simulated plant. **Add device** stands in the card of every runtime. A form asks only what truST cannot know, and says at its
  buttons when the runtime uses the device. What cannot work with the chosen runtime says why, and what to do instead.
- The canvas opens where you left it, with your zoom, the places of what you moved and the groups that you opened, for each
  project. **Show everything** fits it to the window again.
- **Search for devices** looks for everything at once, on the network and on USB, with one click. What it finds waits under the
  canvas until you choose **Add**. Runtimes that announce themselves and chips that you plug in appear by themselves. A found
  EtherCAT bus brings its terminals.
- **Values have names.** You name the registers of a Modbus device, and tick the channels of an EtherCAT bus. truST declares
  each one as a variable of your program. A channel that your program has a variable for keeps that one.
- The forms of EtherCAT and CAN offer the network ports of the runtime's computer. Modbus devices behind one gateway are told
  apart by their unit ID.
- Every setting of the project's files can be changed on the canvas, found by its name or its key, with one sentence that says
  what it does. A save writes only what you changed, keeps comments and order, and says what puts the change to use, with
  **Undo** for the last one. When somebody else changes the file while you are editing, your change never reaches another device.
- A device can be turned off and on again without losing its settings.
- A mistake in a project file stands on the canvas with the setting or the line that is wrong and a button that leads to it, and
  in the settings at the setting itself. Everything that can still be read stays in place.
- Install truST on an ESP32-C6 from the canvas, with a name and a Wi-Fi network. The VS Code extension and the runtime packages
  carry the chip's firmware. `trust-runtime firmware install` needs no folder any more, and takes `--name`, `--wifi` and
  `--json`.
- A chip whose access token is lost has **Install truST** beside **Enter token**, which makes the chip forget what it has stored.
- Change a chip's settings on the canvas. It asks before it restarts the chip. A new Wi-Fi password or access token goes to the
  chip over the USB cable only.
- Update an older truST on a chip or on another Linux computer from its panel.
- Add Siemens S7, EtherNet/IP, CAN, analog, PWM and counter devices from the canvas, and choose the variables of an OPC UA
  server or a TwinCAT controller from the list that it gives. A TwinCAT controller tells its AMS Net ID by itself, and for one
  that does not know your computer yet, truST creates the route.
- Several runtimes of one computer can each have an OPC UA server or take part in the mesh. A new server starts with a port that
  none of the others uses.
- See what a TCP or UDP block sent and received, save it for Wireshark, and test its connection step by step.
- The runtime of the open project appears on the canvas by itself, also when you started it in a terminal.
- The Simulator runs the project's OPC UA, TwinCAT, S7 and EtherNet/IP connections.
- A runtime that is reached from every address of its computer, as each one is that truST installed there, announces the port of
  its control connection in the network (`control_port`). **Search for devices** finds every runtime of a computer with several.

### Changed

- **Download** brings the project's OPC UA, TwinCAT, S7 and EtherNet/IP connections and the list of allowed addresses with the
  program, and asks before a password goes over the network without encryption. Its questions, and those of Online Change, say in
  plain words what happens to the running program.
- `status` and `fleet.topology` of a runtime on a computer name the resource of the program that its last start loaded, as those of
  a chip do. They kept the name that the runtime's process had started with, also after a **Download** of another project.
- A lost device reads the same for every protocol: whether it refuses the connection, does not answer, cannot be reached or
  hung up, and what to check. When a device stops the program, truST names the device. An EtherCAT bus names the terminal that
  dropped out, and both lists when its terminals are not the ones of the project.
- A device that the program switched off, with `Enable` of its `Comm.Link` or of its socket block, says `Switched off` on its card.
  A runtime reports it as the health `switched_off`.
- A **Download** or an **Online Change** that a runtime cannot take says in plain words what it lacks, or which devices the changed
  program does not fit any more, and what to do.
- A runtime that cannot start says why: the port that is taken, with a free one to use, or the line of the program that has the
  error.
- **truST: Install truST on a Computer over SSH…** opens the canvas, where each step shows on the computer. The commands to
  update and to remove truST ask for the computer's address. A computer that lacks something says what, and how to add it.
- **Restart** of a runtime that this computer runs keeps the `RETAIN` values. Every **Restart** asks first and says what becomes of
  the values. `trust-runtime fleet runtime start` takes `--restart warm`.
- The Simulator asks before it leaves another project that it runs.
- **Start** of the Simulator is done as soon as the program runs. It waited 2.5 seconds longer before.
- The extension prepares the compiler that it carries when you open a project, so that the first **Start** need not wait for it.
  A **Start** before that says `Preparing compiler`.
- `trust-runtime toolchain install` takes `--carried`, which installs only the bundle beside the tools, and reports how much is
  unpacked. It removes what a stopped installation left.
- A simulated plant is added in the same window as every other device. Dragging it from a list is gone.
- Adding, changing or removing a device keeps the list of allowed addresses in `[runtime.sockets]` in step.
- A new OPC UA server asks for a login unless you turn that off, and asks before it lets everybody read every variable.
- A Modbus device with an empty list of values exchanges nothing in that direction. One without the list still exchanges all
  inputs or outputs of the program.
- The settings store a password for the operator display as its hash.

### Fixed

- EtherCAT: a program that uses only some channels of a bus no longer stops at its first scan, and a bus with two terminals of
  four channels has the size that the terminals give.
- A deployment keeps the files of the project's S7 and EtherNet/IP connections. One into a folder without versions changes all
  files or none, and a rollback right after an install is no longer refused.
- A new project's `trust-lsp.toml` names the program folder where the editor looks for it.
- The HMI Builder offers the global variables of a `CONFIGURATION` and a `RESOURCE`.
- Simulated Counter and Random inputs use PLC time. Loopback Hold last keeps the sampled outputs between updates. Bit limits
  preserve adjacent inputs.
- A saved change of a connection keeps register mappings, service settings and comments. **Turn on** keeps them too.
- A login inside a broker's address is not shown any more.
- A file of your own that has the name of a file that truST generates is not overwritten.
- `trust-runtime fleet` no longer stops or shows a runtime of another project that has taken the address of one of its own.
- A controller that refuses a login shows **Login required** and asks for its token there.
- An MQTT connection finds the certificate files that it names by a relative path in the project folder, whatever folder the
  runtime was started in. A connection of a runtime on another computer can name files that only that computer has.
- An OPC UA server is saved with the address that answered. A server that listens in every network, as truST's own does, was
  saved as `0.0.0.0`, which leads another computer to itself.
- An OPC UA client that has no connection says why: the server refuses it, closed it or does not answer, or no computer has
  its name. It said `BadNotConnected` whatever the reason was. A server that refuses the login, lacks the security or shows a
  certificate that nobody trusted says that too, and **Choose variables** shows the certificate.
- An OPC UA server or an EtherNet/IP controller that is switched off stays **No connection** until it answers. Its state went
  back to connecting at every new try.
- After Start or Stop the canvas and the controller bar show the same confirmed state.
- A runtime whose picture is too large to read stays on the canvas with its state.
- The devices of a stopped runtime are not shown as connected any more. A runtime on another computer kept them green after
  **Stop**.
- Devices & Connections takes the pins of a chip by their names, such as `GPIO18`, and saves the other settings of
  such a project. It wanted a number, as a Linux computer has it, and called the names a mistake. An ESP32-C6 takes
  the number alone too.
- A pin, an analog channel, a PWM output or a counter that the program does not use yet does not stop the program any more, on
  a computer and on an ESP32-C6. A new project, whose program is empty, ended with a fault as soon as it had a pin.
- A new project starts on an ESP32-C6 as it is. Its simulated inputs and outputs, which need no pins, stopped the program with
  a fault at its first **Start**.
- A chip whose program stopped on a fault says why, in the panel and in the toolbar.
- A chip stays connected while the debugger is attached to it: Devices & Connections, the toolbar and `trust-runtime ctl` on
  the same computer go on, and the card says **Paused** at a breakpoint. A chip serves one program at a time, and it was
  **Not reachable** as soon as **Debug** was pressed. While a **Download** keeps the chip busy, the debugger's buttons say so.
- Two programs that ask a chip on its USB port at the same moment wait for each other. The second one failed at once.
- Several runtimes behind forwarded ports stay with their own computer.
- A runtime that was installed over the network keeps the name that you gave it. After its first program it could be called like
  the resource of that program.
- **Remove truST** leaves no failed service of a runtime that ended with a fault in the computer's list.
