### Fixed

- A project whose `[[io.safe_state]]` names an address that no output image holds, such as the
  hierarchical `%QX1.2.3`, is refused when it is checked or starts. Before, it started, and the next stop
  or fault failed to write the safe state as a whole: no output took its safe value.
