### Added

- Links and QR codes to an HMI page or to equipment (specification 39 §11.2). The runtime display
  opens `/hmi/<page>` at that page, and `/hmi?instance=<path>` at the panel of that equipment over
  its page; `?focus=<object>` outlines an object and `?lang=<tag>` fixes the language. A link names
  a page or a machine and nothing else: it carries no PLC address, no tag and no credential, and
  writing still needs a login and a role. A link that is refused, or that names a page or
  equipment the project does not have, shows the start page with a message at the top.
- The HMI Builder's inspector has a **Link** section for the page being edited and for an object
  that opens a panel for an instance: the runtime address (the selected run target's web server
  until you type one), the link, **Copy link**, and the link's QR code with **Save QR code**, an
  SVG file to print.
