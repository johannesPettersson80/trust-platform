### Fixed

- A force holds over a link: the program reads the forced value of a variable that the runtime
  writes from another device, such as an MQTT tag, an ADS, OPC UA, S7 or EtherNet/IP point, or an
  output of a block of the Comm library. Before, Live Values and every other tool showed the forced
  value, but the program ran on the value of the link, in every scan. Forces of physical inputs,
  markers and outputs held before.
