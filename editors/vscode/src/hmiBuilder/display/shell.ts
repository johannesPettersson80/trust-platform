// The measures of the runtime display's shell (specification 39, §4 items 7 and 11), shared by the
// display's styles and by the editor's screen-size previews, which lay a page out for the area the
// shell leaves it.

/** The top bar's height, and that of the strip a screen with navigation and no top bar shows on a
 * phone display (§4 items 7 and 11). */
export const TOP_BAR_HEIGHT = 56;
/** The side bar's width (§4 item 7). */
export const SIDE_BAR_WIDTH = 232;
/** The tabs' height (§4 item 7). */
export const TABS_HEIGHT = 48;
/** A display narrower than this, in CSS pixels, is a phone display (§4 item 11). */
export const PHONE_BELOW = 600;
/** A display lower than this is a phone display too: a phone turned sideways (§4 item 11), the
 * end of Material Design's compact height class. */
export const PHONE_SHORTER = 480;
/** The media query that holds on a phone display: a width below `PHONE_BELOW` or a height below
 * `PHONE_SHORTER`, with room for a fractional size, which `max-width: 599px` would leave out. */
export const PHONE_QUERY = `(max-width: ${PHONE_BELOW - 0.02}px), (max-height: ${PHONE_SHORTER - 0.02}px)`;

/** Whether a window is a phone display now; false where the window cannot say. */
export function isPhone(view: Pick<Window, "matchMedia"> | null | undefined): boolean {
  return view?.matchMedia?.(PHONE_QUERY).matches ?? false;
}

/** Whether a screen of this size, in CSS pixels, is a phone display: the editor's previews ask. */
export function isPhoneSize(width: number, height: number): boolean {
  return width < PHONE_BELOW || height < PHONE_SHORTER;
}
