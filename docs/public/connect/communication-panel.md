# Devices & Connections

**Devices & Connections** shows everything that belongs to your machine on one canvas: computers and
chips, the runtimes on them, and the devices, servers and other systems that they talk to. You see
what works, what does not and why, and you change every setting there.

![Devices & Connections with a running Simulator, its devices and a runtime on another computer](../assets/images/vscode/vscode-devices-overview.png)

Open it from the **truST** side bar, or run **truST: Open Devices & Connections** from the Command
Palette. The name at the top left is the project that you change. If you have several projects open,
choose the project there.

## What You See

- **A frame is a computer or a chip.** *This computer* is the one that VS Code runs on.
- **A card in it is a runtime.** It runs your program. The *Simulator* is a runtime on this computer
  that needs no hardware. The card says how it is, for example **Running · 0.4 ms** with the time of
  one cycle, and offers the next step, such as **Start** or **Download**.
- **The cards below are its devices and other systems**, such as a Modbus device, an MQTT broker or an
  OPC UA server.
- **A solid line works or has reported a problem. A dashed line has not proven anything yet.** The line
  from *This computer* to another computer shows how VS Code reaches it.

Click anything to open its panel at the right. It says how the thing is, what that means and what you
can do. **List** shows the same things as a table.

Nothing changes when you look around: selecting, searching and closing write nothing.

## Find What Is There

Choose **Search for devices**. truST looks on the network and on USB, for all kinds of equipment at
once. What it finds appears below the canvas, under **Found around this computer**.

![Found around this computer: runtimes, a computer and devices, each with an Add button](../assets/images/vscode/vscode-devices-search.png)

Choose **Add** on what you want to keep. The form that opens is already filled in. Close the shelf
when you are done; what you did not add is forgotten.

The canvas also shows by itself a runtime that announces itself on the network and a chip that you
plug in.

If something is missing, open **Options**. There you can type an address, or look for one kind of
device only.

## Add Something By Hand

Choose **Edit**. Every place where something can be added shows a plus. Click the plus where it
belongs, and only what fits there is offered:

| The plus | Adds |
| --- | --- |
| on the canvas | a computer, a chip, or a runtime that you already have |
| in a computer | a runtime there |
| at a runtime | a device, a server, another system or a simulated plant |

Choose **Done** when you are finished. **Add** at the top right offers everything in one window.

[Add A Device](add-a-device.md) goes through it step by step. To set up a computer or a chip, see
[Install On Target](../operate/install-on-target.md).

## Change A Setting

Open the item's **Settings**. The most used ones come first, and the others are in the sections below.
Type a word to find a setting by its name or by its key in the file. Each says what it does and what
its default is.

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
| **Login required** | Choose **Enter token**. The token is the `auth_token` in that runtime's `runtime.toml`. |
| **Not trusted yet** | Compare the certificate's fingerprint, then choose **Trust this runtime**. |
| **Port in use** | Another program uses the port. Choose **Use port …** to take a free one. |
| **Did not start** | Choose **Show it** to go to the line of your program that has the error. |
| **No program** | Choose **Download**. |
| **runtime.toml has a mistake** | Choose **Settings**, or **Open runtime.toml** for a line that cannot be read. It leads to what is wrong. |
| **Not active yet** | You saved a change. Choose **Restart** to use it. |

The strip at the bottom counts faults and warnings. Click it to see them all in one list.

## Control A Runtime

**Start** and **Stop** on a runtime's card control its program. A runtime that already ran before you
opened VS Code is controlled after **Connect**; **Disconnect** leaves its program as it is.

**Restart** stops the program and starts it again with the saved settings. It asks first and says what
becomes of the values: `RETAIN` variables keep theirs, and the Simulator starts from the beginning.

**Set as run target** makes a runtime the one that the side bar, **Live Values** and **Debug** use.
[Debugging And The Controller Bar](../operate/debugging-and-runtime-panel.md) says more about it.

A runtime of your project that you started in a terminal appears by itself, beside the Simulator.

## See What A Connection Sends

A TCP or UDP block of your program is a card too. Its **Activity** shows what it sent and received.
**Save capture…** writes a file that Wireshark opens. **Diagnose** tests the connection step by step
and says where it stops.

## Keyboard

| Key | Does |
| --- | --- |
| **Tab**, **Enter** | go to an item, open it |
| **/** | search |
| **Escape** | close what is open |

## Next

- [Add A Device](add-a-device.md)
- [Protocol Matrix](protocol-matrix.md)
- [External Systems](external-systems/index.md)
- [Devices And Fieldbus](devices-and-fieldbus/index.md)
- [Runtime To Runtime](runtime-to-runtime/index.md)
