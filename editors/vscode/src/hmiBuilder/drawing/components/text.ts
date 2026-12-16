// Text: words or a bound value, in the size of its variant — heading, body or caption (§5.1).

import { fitWidth, formatValue } from "../format";
import type { DrawFrame, HmiObjectModel } from "../model";
import { stateAttributes, token } from "../parts";
import { el, SvgNode, text } from "../svg";
import { TEXT_VARIANTS, textVariant } from "../textStyle";
import { liveValueOf } from "../values";
import { wrapLines } from "../wrap";

export function drawText(object: HmiObjectModel, drawFrame: DrawFrame): SvgNode {
  const height = object.size[1];
  const variant = textVariant(object.variant);
  const live = liveValueOf(object, "text", drawFrame);
  const unknown = live?.state === "unknown";
  const content = live ? (unknown ? "?" : formatValue(live.value, object)) : (object.text ?? "");
  // On a phone display a text wraps, and its box has grown to hold its lines (§4 item 5); a bound
  // text keeps one line, since the layout does not depend on values.
  const lines = drawFrame.phone && !live ? wrapLines(content, object.size[0], variant.size, variant.weight) : [content];
  const first = height / 2 - ((lines.length - 1) * variant.line) / 2 + variant.size * 0.35;
  return el(
    "g",
    { class: "hmi-object hmi-text", ...stateAttributes(live) },
    lines.map((line, index) =>
      // Text that does not fit is cut with "…" (§14.5 item 6).
      text(fitWidth(line, object.size[0], variant.size, variant.weight), {
        x: 0,
        y: first + index * variant.line,
        fill: unknown ? token("unknown") : token(variant.colour),
        "font-size": variant.size,
        "font-weight": variant.weight,
        "letter-spacing": variant === TEXT_VARIANTS.heading ? -0.3 : undefined,
      }),
    ),
  );
}
