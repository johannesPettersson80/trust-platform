### Fixed

- Devices & Connections calls the mesh's `publish` "Published variables" and its `subscribe` "Subscriptions", with the
  settings' own description: a published name is a variable of the program, such as `P1.LampOut`, a member or an array
  element, not a topic. The form used to call them "Publish topics" and "Topic patterns this runtime publishes.".
