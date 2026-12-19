# Add A Device

Add and configure any device or service from [Devices & Connections](communication-panel.md), using a
typed form — you never hand-edit `io.toml`.

## 1. Find equipment or add it manually

Choose **Search for devices**. Computers, USB equipment and network services
appear on the canvas as truST finds them. Pick the items to keep. **Dismiss**
clears the preview. To enter an address yourself, choose **Edit** and use the empty **+** outside the computer frames.

## 2. Choose a runtime and protocol

Choose **Edit** and click the empty **+** inside the program that will use
the device. Check the computer and runtime at the top of the picker. It shows
what you can add there. The run target stays selected while you work on
another program.

- **Simulation** offers simulated plants where supported.
- **Devices and I/O** includes Modbus, EtherCAT, GPIO, simulated and loopback I/O.
- **Read tags from another PLC or server** offers OPC UA and ADS clients.
- **Share truST values** offers OPC UA and ADS servers.
- **Send and receive messages** includes MQTT.
- **Advanced integrations** includes Mesh, OpenOT, Realtime T0 and Cloud.

![The Add connection picker for the Simulator on This computer](../assets/images/vscode/vscode-add-device-picker.png)

## 3. Fill the typed form

Pick a protocol and truST renders its form from the runtime's own schema — every field has a label,
a safe default, and inline help; required fields are marked. As you fill it in, a **DRAFT** node previews
on the canvas.

![The Add Modbus TCP form beside the canvas, where a Modbus TCP DRAFT node previews the device](../assets/images/vscode/vscode-add-device-modbus-form.png)

*A typed form per protocol, here Modbus TCP: device address, unit ID, register starts, timeout and
what the runtime does on an error, each with a default and help. The **DRAFT** node on the canvas
previews the device until you save it.*

Use **Save** to write the connection to the named program’s project, even
if the program is stopped. **Test** and **Apply to running runtime** use
the named controller. If only a live connection is available, the form
offers the operations that controller supports. **Save** needs its project.

The OPC UA server's form never shows the user name and password that the project saves for the
server. Leave both fields empty and **Save** keeps the saved login; type a new value to replace it,
or tick **Remove saved login** to save the server without it. A server without anonymous access
needs a login, so it then takes a new user name and password.

The OPC UA client's form shows each connection without the user name and password that the
project saves for it: `auth` says whether it signs in with a user name, and `username_set` whether
one is saved. **Save** keeps a connection's saved login while the connection keeps its `name` and
its server (`endpoint_url`). Give a new `password` to replace the saved one, or a new `username`
together with its password. A connection that you move to another server, or rename, needs its
login again, and one whose security you change (`security_policy`, `security_mode` or
`trust_server_certificate`) needs its password again, so that a saved password is never sent to a
server, or over a connection, that it was not saved for.

## Discover and browse

- Choose **Search for devices** to find available devices, servers and runtimes.
  Look at the protocol and address before connecting. A result means the device
  was seen. Its connection status shows whether it responds.
- **Browse** (on a saved OPC UA client, ADS client, or EtherCAT node) reads the target's live address
  space or PDO channels so you can select symbols to add, instead of naming them by hand.

Each protocol's own guide walks through its specific discover/browse/test flow — see
[External Systems](external-systems/index.md) and [Devices And Fieldbus](devices-and-fieldbus/index.md).

## Next

- [Devices & Connections](communication-panel.md)
- [Modbus TCP](external-systems/modbus-tcp.md)
- [MQTT](external-systems/mqtt.md)
- [OPC UA](external-systems/opc-ua.md)
- [Beckhoff ADS](external-systems/ads.md)
