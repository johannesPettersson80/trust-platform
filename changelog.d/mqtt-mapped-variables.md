### Fixed

- A variable that an MQTT mapping fills keeps its own value, such as its initial value, until the first
  message of its topic. It was set to 0 at the first scan, which stopped the PLC when the variable's
  range or enumeration has no 0 (specification 32 §5).
- An MQTT message with a number that its variable cannot hold, outside a subrange or undeclared in an
  enumeration, is a message that does not convert, so that `on_error` decides what follows. It stopped
  the PLC, also under `on_error = "warn"` (specification 32 §6 and §8).
- Two `mqtt` drivers with mappings in one project exchange each its own variables. They took and
  published each other's values (specification 32 §5).
- The safe state publishes for a mapped variable that it does not name the value that was published
  last. After a cycle that failed once its programs had run, such as by a failed save of the retained
  values, it published what that cycle had set (specification 11 §6.6, 32 §5).
- An MQTT mapping of a variable at a hierarchical address, such as `%IX1.2.3`, fills that variable. It
  filled the input at `%IX1.3` (specification 32 §5).
