// Text wrapped at spaces (specification 39, §4 item 5, "Phone display"): the lines a text needs
// in a width, measured with the font's widths. The drawers and the layout call it with the same
// arguments, so a box grows by the lines its drawer draws.

import { textWidth } from "./measure";

/**
 * The lines of `content` in `width` pixels at a size and weight: words, split at spaces, fill a
 * line as long as it fits; a word wider than the width breaks after the last letter that fits
 * (at least one letter). An empty text is one empty line.
 */
export function wrapLines(content: string, width: number, size: number, weight: number): string[] {
  const lines: string[] = [];
  let line = "";
  for (const word of content.split(" ").filter((part) => part.length > 0)) {
    const joined = line ? `${line} ${word}` : word;
    if (textWidth(joined, size, weight) <= width) {
      line = joined;
      continue;
    }
    if (line) lines.push(line);
    let letters = Array.from(word);
    while (letters.length > 1 && textWidth(letters.join(""), size, weight) > width) {
      let fit = 1;
      while (fit < letters.length - 1 && textWidth(letters.slice(0, fit + 1).join(""), size, weight) <= width) fit += 1;
      lines.push(letters.slice(0, fit).join(""));
      letters = letters.slice(fit);
    }
    line = letters.join("");
  }
  lines.push(line);
  return lines;
}
