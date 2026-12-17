// The text component's variants (specification 39, §5.1) and, on a phone display, the height of a
// line of them (§4 item 5): the drawer and the layout read one table.

/** A text variant: its size and weight, its colour token and the height of a line of it. */
export const TEXT_VARIANTS = {
  heading: { size: 26, weight: 650, colour: "text", line: 34 },
  body: { size: 18, weight: 500, colour: "text", line: 24 },
  caption: { size: 14, weight: 500, colour: "muted", line: 20 },
} as const;

/** The variant of a text object: body unless it names another. */
export function textVariant(variant: string | undefined): (typeof TEXT_VARIANTS)[keyof typeof TEXT_VARIANTS] {
  return TEXT_VARIANTS[(variant ?? "body") as keyof typeof TEXT_VARIANTS] ?? TEXT_VARIANTS.body;
}
