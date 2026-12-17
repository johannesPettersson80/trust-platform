// A socket block's `Diagnose` in Devices & Connections (specification 25 §5.13). The language server
// tests the block's link at the block's runtime through `trust-lsp.devicesCanvasAct` `diagnose`
// (§5.15) and answers the drawer's steps and cause, or why there are none; this module forwards the
// drawer's request and the answer.

import { requestCanvasAct, type CanvasLiveRuntime } from "./canvasCommands";
import type { PostToCanvas, TrafficMessage } from "./socketTraffic";

/** Shown when the server's reply holds neither a diagnosis nor a notice. */
const NO_DIAGNOSIS = "The language server answered no diagnosis.";

/**
 * Tests the block's link and answers the drawer the server's result: the steps and the cause, or the
 * error in their place. A server that cannot answer gives its notice's text as the error.
 */
export async function diagnoseSocket(
  message: TrafficMessage,
  runtime: CanvasLiveRuntime | undefined,
  post: PostToCanvas,
): Promise<void> {
  const reply = await requestCanvasAct("diagnose", { link: message.link }, { runtime });
  post({
    type: "diagnosis",
    request: message.request,
    result: reply.result ?? { error: reply.notice?.text ?? NO_DIAGNOSIS },
  });
}
