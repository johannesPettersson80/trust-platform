### Fixed

- In Devices & Connections, the add form adds its device once. A double click on Save, or
  `Apply to running runtime` followed by Save, added the device twice, and a double click on
  `Confirm remove` also removed the next connection of the protocol. A form's actions now wait for
  the answer of its request, and a successful `Apply to running runtime` closes the add form and
  selects the added connection, as Save does (specification 25 §5.9).
