// Display copy for the workspace slot (§5.14). Runtime creation and installation
// belong to a specific computer and stay on that computer's card.
export const HOST_OPTIONS = [
  {
    id: "install",
    label: "Install a runtime",
    detail: "Install truST on this computer over SSH.",
  },
  {
    id: "connect",
    label: "Connect existing runtime",
    detail: "Use a control address or forwarded port for this computer.",
  },
] as const;

export const WORKSPACE_OPTIONS = [
  {
    id: "install",
    label: "Add computer by address",
    detail: "Enter a hostname or IP address. You can install a runtime on that computer later.",
  },
  {
    id: "connect",
    label: "Connect existing runtime",
    detail: "Enter the runtime address or choose a USB serial port.",
  },
  {
    id: "chip",
    label: "Install truST on a chip",
    detail: "Choose a supported board and its firmware files.",
  },
] as const;
