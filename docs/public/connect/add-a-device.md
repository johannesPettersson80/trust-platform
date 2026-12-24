# Add A Device

This adds a Modbus device to a runtime. Every other device, server and system works the same way.

## 1. Say Where It Belongs

Open [Devices & Connections](communication-panel.md). Every runtime has **Add device** at the bottom of its
card. Choose it on the runtime that shall use the device.

If the device is switched on and in your network, **Search for devices** may find it. Then choose
**Add** on it, and the next steps are already done.

## 2. Choose What It Is

![The window with everything that a runtime can use, grouped, with a search field](../assets/images/vscode/vscode-add-device-picker.png)

The window shows what this runtime can use. Type a word, such as `modbus`, to find it faster.

## 3. Say Where It Is And What You Need From It

![The form of a Modbus device: its address, its unit ID and the values that the program reads](../assets/images/vscode/vscode-add-device-modbus-form.png)

The form asks only what truST cannot know. Everything else has a default and is under
**More settings**.

- **Address** is the one of the device in the network. The standard port is added by itself.
- **The program reads** and **The program writes** hold the values. Choose **Add** below them for each value,
  and give it a name for your program, such as `Level`, the kind and the number of its register from the
  device's manual, and its type.
- **Test** tries the connection from where your program will run.
- **Add** writes the device into the project.

A value that does not fit is refused at its field, with what fits.

## 4. Use Its Values

truST declares the values for your program, so you use them by their names. **Show in the program** leads to
the declarations. How they get their names depends on the kind of device:

- **Modbus, Siemens S7 and EtherNet/IP**: the names that you typed in the form.
- **EtherCAT**: each channel of a terminal gets a variable, such as `EL1008_1_Channel_3` for the third
  channel of the terminal at place 1. **Choose channels** in the panel says which of them you want.
- **OPC UA and TwinCAT**: choose **Choose variables** and tick the ones that you need.
- **Pins, analog, PWM, counters, CAN and MQTT** give your program addresses: `%IX0.0` is the first input bit,
  `%QW0` the first output word. Declare a variable at the address that the panel names. Pins, analog, PWM and
  counters belong to the board that the runtime runs on, so they stand inside its card, under
  **Built-in I/O**.

Until your program uses a device, its card says **Not used yet**. Then start the program. The card turns to
**Connected**, and its panel shows the values.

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
