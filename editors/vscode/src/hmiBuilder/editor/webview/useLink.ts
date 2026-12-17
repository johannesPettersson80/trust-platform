// What the Link section needs from the editor's host (specification 39, §11.2 item 6): the file being edited
// and the runtime address a link to it starts with. The webview shows what the language server makes of them
// (`trust-lsp.hmiPageLink`) and keeps no rule of its own.

import { useEffect, useMemo, useState } from "react";

import type { HostToWebview } from "../messages";
import type { VsCodeApi } from "./vscodeApi";

export interface LinkContext {
  /** The file being edited, as a path in the project. */
  file: string;
  /** The runtime address a link starts with: the one typed for the workspace, else the selected run target's
   * web server; empty when there is neither. */
  address: string;
  /** An address was typed. */
  onAddress(address: string): void;
  /** The language server accepted the address typed (or it was cleared): the host remembers it for the
   * workspace. A refused address is never remembered, so no credential is kept. */
  onRemember(address: string): void;
  /** The section is shown without an address: the host looks for the run target's web server again. */
  onAsk(): void;
  /** The QR code's image, to save in a file the user chooses. */
  onSave(svg: string, fileName: string): void;
  /** The link's text, for the clipboard. */
  onCopy(text: string): void;
}

/** The Link section's context, none until the host has said which file this is. */
export function useLink(api: VsCodeApi): LinkContext | undefined {
  const [state, setState] = useState<{ file: string; address: string }>();
  useEffect(() => {
    const onMessage = (event: MessageEvent<HostToWebview>): void => {
      const message = event.data;
      if (message?.type !== "link") return;
      // A message without an address leaves the one shown: the host found none now.
      setState((current) => ({ file: message.file, address: message.address ?? current?.address ?? "" }));
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);
  return useMemo(
    () =>
      state && {
        ...state,
        onAddress: (address: string) => setState((current) => current && { ...current, address }),
        onRemember: (address: string) => api.postMessage({ type: "linkAddress", address }),
        onAsk: () => api.postMessage({ type: "linkAsk" }),
        onSave: (svg: string, fileName: string) => api.postMessage({ type: "saveQr", svg, fileName }),
        onCopy: (text: string) => api.postMessage({ type: "copy", text }),
      },
    [state, api],
  );
}
