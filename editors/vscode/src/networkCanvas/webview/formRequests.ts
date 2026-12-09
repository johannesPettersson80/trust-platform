import { useCallback, useEffect, useRef, useState } from "react";

// The canvas's forms send one request at a time (specification 25 §5.9). From a form's Save, Enable,
// Disable, Confirm remove, Test or Apply to running runtime until the host answers it
// (`formAnswered`, which brings the request's result to the canvas, useCanvasHostState), those actions
// of every form are disabled and a second click sends nothing: a double click on the add form's Save
// added the device twice (checklist G540). This is view state only; whether and how an action applies
// is Rust's.

/** The messages of a form's actions, each of which the host answers with `formAnswered`. */
const FORM_ACTIONS: ReadonlySet<string> = new Set([
  "commSave",
  "commApply",
  "commApplyLive",
  "commTest",
  "commRemove",
  "commDisable",
]);

export interface FormRequests {
  /** Whether a form's request waits for its answer. */
  readonly busy: boolean;
  /** Posts `message` to the host, except a form's action while another one waits for its answer. */
  readonly post: (message: unknown) => void;
}

export function useFormRequests(post: (message: unknown) => void): FormRequests {
  const [busy, setBusy] = useState(false);
  // Read and set at the click itself, so that a second click before the next render sends nothing.
  const waiting = useRef(false);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      const message = event.data as Record<string, unknown> | null | undefined;
      if (message?.type === "formAnswered") {
        waiting.current = false;
        setBusy(false);
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);

  const postForm = useCallback(
    (message: unknown) => {
      const type = message && typeof message === "object" ? (message as { type?: unknown }).type : undefined;
      if (typeof type === "string" && FORM_ACTIONS.has(type)) {
        if (waiting.current) {
          return;
        }
        waiting.current = true;
        setBusy(true);
      }
      post(message);
    },
    [post]
  );

  return { busy, post: postForm };
}
