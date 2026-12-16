### Fixed

- A runtime whose mDNS name, `<service_name>-<resource name>`, was longer than the 63 bytes that a
  DNS label holds was never announced, so no truST client found it, and nothing said why. Setup mode
  in a project folder with a long name had the same fault. The announced name is now shortened to 58
  bytes, and truST's lists still show the whole resource name (specification 11, runtime discovery).
- A runtime that stops is now removed from the discovery list also when its announced name was
  shortened, or renamed by mDNS because another runtime held it, and the removal of one runtime no
  longer removes another one with the same name.
