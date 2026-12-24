# Devices & Connections

**Devices & Connections** shows everything that belongs to your machine on one canvas: computers and
chips, the runtimes on them, and the devices, servers and other systems that they talk to. You see
what works, what does not and why, and you change every setting there.

![Devices & Connections with a running Simulator, its devices and a runtime on another computer](../assets/images/vscode/vscode-devices-overview.png)

Open it from the **truST** side bar, or run **truST: Open Devices & Connections** from the Command
Palette. The name at the top left is the project that you change. If you have several projects open,
choose the project there.

## What You See

- **A frame is a computer or a chip.** Its head has its name and its address. Your own computer is there from
  the start.
- **A large card in it is a truST runtime.** It runs your program. The card says how it is, for example
  **Running · 0.4 ms** with the time of one cycle, and has the next step beside it, such as **Start** or
  **Stop**. The *Simulator* is a runtime on this computer that needs no hardware.
- **The small cards below are the devices and other systems** that a runtime reaches over a cable or a
  network, such as a Modbus device, an MQTT broker or an OPC UA server. Each says how its connection is.
  Several of one kind stand together in one area.
- **A line only says that two things are connected**, and its name says how. All lines look the same. A
  lock means that the connection is encrypted. A device that several runtimes use is one card with a line
  from each of them.
- **Inside the runtime's card** stands what belongs to the runtime itself: **Built-in I/O**, which is the
  inputs and outputs of the board that it runs on, and what **lets others read it**, such as its **HMI**.

Click anything to open its panel at the right. It says how the thing is, what that means and what you
can do. **List** shows the same things as a table.

Nothing changes when you look around: selecting, searching and closing write nothing.

## From An Empty Project To A Running Plant

1. **Open the canvas.** This computer is there, with the Simulator in it. **Start** on the Simulator tries your
   program without any hardware.
2. **Bring in the computer or chip that will run the plant**, unless it is this one. **Search for devices** finds
   it, or choose **Add**, then **truST runtime** and **Another device**, and type its address.
3. **Add a runtime for each program** that will run on a computer: **Add runtime** in the head of its frame.
4. **Add the devices** that the program uses: **Add device** at the bottom of the runtime's card.
5. **Bring the program there**: **Download** on the runtime's card. A runtime of this computer needs none.
6. Choose **Start**.

## Find What Is There

Choose **Search for devices**. truST looks on the network and on USB, for all kinds of equipment at
once. What it finds appears below the canvas, under **Found around this computer**.

![Found around this computer: runtimes, a computer and devices, each with an Add button](../assets/images/vscode/vscode-devices-search.png)

Choose **Add** on what you want to keep. The form that opens is already filled in. A computer or a chip
without a runtime offers **Install truST** instead. Close the shelf when you are done; what you did not
add is forgotten.

The canvas also shows by itself a runtime that announces itself on the network and a chip that you
plug in.

If something is missing, open **Options**. There you can type an address, or look for one kind of
device only.

## Add Something By Hand

- **A device**: choose **Add device** at the bottom of the runtime that shall use it. The window offers what this
  runtime can use.
- **A runtime on a computer of the canvas**: choose **Add runtime** in the head of its frame. A computer can have
  several, each with a program of its own. truST installs itself on a Linux computer; on another Windows computer
  or Mac you install it there once. A chip runs one runtime for now, so its button is grey and says so.
  A runtime of this computer has a folder of its own in your project, with a small program: **Open program** in its
  panel opens it.
- **Another computer or a chip**: choose **Add** at the top right, then **truST runtime** and **Another device**.
  You type its address, and truST finds out what is there. It installs itself on a Linux computer that has no
  runtime yet.

[Add A Device](add-a-device.md) goes through it step by step. To set up a computer or a chip, see
[Install On Target](../operate/install-on-target.md).

**Which project a device goes to.** The Simulator runs your project, and a runtime elsewhere has it from its first
**Download**. A device that you add to one of them goes into your project, also when another runtime is the run
target, and a runtime elsewhere gets it with the next **Download**. A runtime that got another program since shows
none of your devices: open the project of that program, or bring yours there with **Download**.

## Change A Setting

Open the item's **Settings**. The most used ones come first, and the others are in the sections below.
Each setting says in one sentence what it does. The button with the **i** beside it tells more and names the
key in the file. Type a word to find a setting by its name or its key.

**Save** writes the change and says when it is used. **Undo** takes back the last change that you saved.
Your files keep their order, their comments and everything else that you did not change.

Every setting of these files can be changed here: `runtime.toml`, `io.toml`, `ads.toml`,
`opcua_client.toml`, `s7.toml`, `enip.toml`, `simulation.toml`, `plant.toml`, `hmi/screen.toml`,
`trust-lsp.toml`, `trust.toml`, `fleet.toml` and a chip's `device.toml`. The
[configuration reference](../reference/config/index.md) describes them.

- **Turn off** keeps a device and its settings and stops using it. **Turn on** uses it again.
- **Remove from the project** deletes its settings after a question.

When somebody changed the file while you were editing, truST writes nothing and says so. What you typed
stays while it still belongs to the same device: check it and save again. When the device has moved in
the file or is gone, truST takes your change back, so that it never reaches another device.

## When Something Is Wrong

The card says it in one or two words. The panel says what happened, what to check, and has the button
that helps:

| The card says | What you do |
| --- | --- |
| **No connection** | Check that the device is on and that its address is right. The runtime tries again by itself. |
| **Login required** | Choose **Enter token**. The token is the `auth_token` in that runtime's `runtime.toml`, or the `token` in a chip's `device.toml`. A chip whose token is lost: connect it with a USB cable and choose **Install truST**. The chip then forgets what it has stored. |
| **Not trusted yet** | Compare the certificate's fingerprint, then choose **Trust this runtime**. |
| **Port in use** | Another program uses the port. Choose **Use a free port**. |
| **Did not start** | The panel says why. Choose **Open file** to go to the line of your program that has the error, or **Show log**. |
| **No program** | Choose **Download**. |
| **runtime.toml has a mistake** | Choose **Open file**, or **Settings**, where the reason stands at the setting that is wrong. |
| **Check settings** | The panel says which setting of the device is wrong. Correct it in **Settings**. |
| **Not active yet** | You saved a change. Choose **Restart** to use it, or **Download** for a runtime on another computer. |

The strip at the bottom counts the problems. Click it to see them all in one list.

A device at a chip reads **In use** while the program runs. The chip works with it, and does not say
whether it answers.

## Control A Runtime

**Start** and **Stop** on a runtime's card control its program, also when it already ran before you opened
VS Code. A button turns until the canvas shows what came of it.

**Download** brings your project to a runtime elsewhere, and **Online Change** brings a change while its
program runs. A runtime of this computer runs the saved program of its own folder: **Start** takes every
change of it, and **Online Change** brings one while it runs.

**Connect** joins VS Code to a runtime for live values and debugging. **Disconnect** ends that and leaves
the program as it is.

**Restart** stops the program and starts it again with the saved settings. It asks first and says what
becomes of the values: `RETAIN` variables keep theirs, and the Simulator starts from the beginning.

**Set as run target** makes a runtime the one that the side bar, **Live Values** and **Debug** use.
[Debugging And The Controller Bar](../operate/debugging-and-runtime-panel.md) says more about it.

A runtime of your project that you started in a terminal appears by itself, beside the Simulator.

## See What A Connection Sends

A TCP or UDP block of your program is a card too. Its **Activity** shows what happened to the connection
and what it sent and received. **Save capture…** writes a file that Wireshark opens. **Test** checks the
connection step by step and says where it stops.

## Keyboard

| Key | Does |
| --- | --- |
| **Tab**, **Enter** | go to an item, open it |
| arrow keys | go from card to card |
| **/** | search |
| **Escape** | close what is open |

## Next

- [Add A Device](add-a-device.md)
- [Protocol Matrix](protocol-matrix.md)
- [External Systems](external-systems/index.md)
- [Devices And Fieldbus](devices-and-fieldbus/index.md)
- [Runtime To Runtime](runtime-to-runtime/index.md)
