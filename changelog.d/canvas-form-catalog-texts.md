### Fixed

- The setup forms of the Devices & Connections canvas show the communication catalog's words, as the Devices panel does:
  - an empty OPC UA server pattern list says that the server publishes every variable, not "No globals selected yet.";
  - an allowed ADS client's fields read `AMS Net ID`, `Source IP` and `Source CIDR`, and each client offers both
    `Source IP` and `Source CIDR`;
  - Add starts a new item empty instead of copying the first one, so a new peer address or ADS client no longer begins
    as a duplicate;
  - a list of OPC UA or ADS client connections offers no Add, since its connections come from Discover or Browse.
