# Add A Device

This adds a Modbus device to a runtime. Every other device, server and system works the same way.

## 1. Say Where It Belongs

Open [Devices & Connections](communication-panel.md) and choose **Edit**. Under each runtime there is
now a plus with the word **Device**. Click the one of the runtime that shall use the device.

If the device is switched on and in your network, **Search for devices** may find it. Then choose
**Add** on it, and the next steps are already done.

## 2. Choose What It Is

![The window with everything that a runtime can use, grouped, with a search field](../assets/images/vscode/vscode-add-device-picker.png)

The window shows what this runtime can use. Type a word, such as `modbus`, to find it faster.

## 3. Give Its Address

![The form of a Modbus device: its address and its unit ID](../assets/images/vscode/vscode-add-device-modbus-form.png)

The form asks only what truST cannot know. Everything else has a default and is under
**More settings**.

- **Test** tries the connection from where your program will run.
- **Add** writes the device into the project.

A value that does not fit is refused at its field, with what fits.

## 4. Use Its Values

What you do next depends on the kind of device:

- **A device with inputs and outputs**, such as Modbus, EtherCAT or GPIO, gives your program
  addresses: `%IW0` reads its first input word, `%QW0` writes its first output word. Until a variable
  uses them, the card says **Not used yet**.
- **A server or a controller**, such as OPC UA, TwinCAT, S7 or EtherNet/IP, has variables with names.
  Choose **Choose variables** and tick the ones that you need. truST declares them for your program.

Then start the program. The card turns to **Connected**, and its panel shows the values.

## Servers That Ask Something

**Choose variables** says what a server wants, and helps:

- **A login.** Type the user name and the password. truST uses them for this server only.
- **To be trusted.** Compare the fingerprint of its certificate, then choose **Trust this server**.
- **To know truST.** Some servers accept only certificates that they know. Choose **Save the
  certificate** and add the file on the server.
- **A route.** A TwinCAT controller answers only computers that it has a route to. Sign in once as its
  administrator, and truST creates the route.

truST never shows a saved password again and sends it to no other server. When you give the
connection another address or another user, it asks for the password again.

## Next

- [Devices & Connections](communication-panel.md)
- [Modbus TCP](external-systems/modbus-tcp.md)
- [MQTT](external-systems/mqtt.md)
- [OPC UA](external-systems/opc-ua.md)
- [Beckhoff ADS](external-systems/ads.md)
- [Siemens S7](external-systems/s7.md)
- [EtherNet/IP](external-systems/ethernet-ip.md)
