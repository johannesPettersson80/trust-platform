// How many lines a text takes, so that a card is exactly as high as what stands in it (specification 25
// §5.11). It measures with the window's own font, and estimates where there is no window.

/** How a text is written. */
export interface Hand {
  size: number;
  weight?: number;
  mono?: boolean;
}

/**
 * After these a long name may go on in the next line, as `Name` in `look` writes it. An address stays whole,
 * with its port.
 */
export const BREAKS = /(?<=[\s_\-/])|(?<=\.)(?!\d)/;
/** Fonts round differently on screen than on paper. */
const SPARE = 1.02;

const widths = new Map<string, number>();
let pen: CanvasRenderingContext2D | null | undefined;

function penOf(): CanvasRenderingContext2D | null {
  if (pen === undefined) {
    pen =
      typeof document === "undefined" || typeof CanvasRenderingContext2D === "undefined"
        ? null
        : document.createElement("canvas").getContext("2d");
  }
  return pen;
}

/** The width of a character in parts of the font's size, on the wide side. */
function estimate(character: string): number {
  if (/[ijl.,:;|!'()[\]]/.test(character)) {
    return 0.38;
  }
  if (/[\sfrt\-/]/.test(character)) {
    return 0.45;
  }
  if (/[mwMW@%]/.test(character)) {
    return 1.05;
  }
  return /[A-Z0-9]/.test(character) ? 0.74 : 0.66;
}

/** The width of a text in pixels. */
export function widthOf(text: string, { size, weight = 400, mono = false }: Hand): number {
  if (mono) {
    return text.length * size * 0.61;
  }
  const key = `${weight} ${size}px ${text}`;
  const known = widths.get(key);
  if (known !== undefined) {
    return known;
  }
  const context = penOf();
  let width: number;
  if (context === null) {
    width = [...text].reduce((sum, character) => sum + estimate(character) * size, 0);
  } else {
    const page = document.querySelector("main") ?? document.body;
    context.font = `${weight} ${size}px ${window.getComputedStyle(page).fontFamily}`;
    width = context.measureText(text).width * SPARE;
  }
  widths.set(key, width);
  return width;
}

/** How many lines `text` takes in `room` pixels, and never more than `most`. */
export function linesOf(text: string, room: number, hand: Hand, most: number): number {
  let lines = 1;
  let used = 0;
  for (const part of text.trim().split(BREAKS)) {
    const width = widthOf(part, hand);
    const seen = widthOf(part.trimEnd(), hand);
    if (used > 0 && used + seen > room) {
      lines += 1;
      used = 0;
    }
    // A part without a place to break goes on in the next lines.
    lines += Math.max(0, Math.ceil(seen / room) - 1);
    used = seen > room ? seen % room : used + width;
  }
  return Math.min(most, lines);
}

/** In how many rows chips of these widths stand, `gap` apart. */
export function rowsOfChips(chips: number[], room: number, gap: number): number {
  let rows = chips.length === 0 ? 0 : 1;
  let used = 0;
  for (const chip of chips) {
    if (used > 0 && used + gap + chip > room) {
      rows += 1;
      used = 0;
    }
    used += (used > 0 ? gap : 0) + Math.min(chip, room);
  }
  return rows;
}
