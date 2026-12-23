// Runtimes tell times in UTC; the page shows them as the clock beside the user does.

const TWO = (part: number) => String(part).padStart(2, "0");

/** The time of day of `time`, to the millisecond when `exact`, with its date when that is not today. */
export function clock(time: string, exact = false): string {
  const at = new Date(time);
  if (Number.isNaN(at.getTime())) {
    return time;
  }
  const day = `${at.getFullYear()}-${TWO(at.getMonth() + 1)}-${TWO(at.getDate())} `;
  const hour = `${TWO(at.getHours())}:${TWO(at.getMinutes())}:${TWO(at.getSeconds())}`;
  const today = at.toDateString() === new Date().toDateString();
  return `${today || exact ? "" : day}${hour}${exact ? `.${String(at.getMilliseconds()).padStart(3, "0")}` : ""}`;
}

/** `text` with each time in it as the user's clock shows it. */
export function withClock(text: string): string {
  return text.replace(/\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?Z/g, (time) => clock(time));
}
