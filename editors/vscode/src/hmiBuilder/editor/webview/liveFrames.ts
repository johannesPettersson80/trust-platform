import { isPhoneSize, SIDE_BAR_WIDTH, TABS_HEIGHT, TOP_BAR_HEIGHT } from "../../display/shell";
import type { HmiPageModel } from "../../drawing/model";
import type { ScreenModel } from "../messages";

/** Every path the page's objects bind, once each, in the page's order (§11, item 6). */
export function boundPaths(page: HmiPageModel): string[] {
  const paths: string[] = [];
  for (const object of page.object) {
    for (const binding of Object.values(object.bind)) {
      for (const path of [binding.path, binding.quality]) if (path && !paths.includes(path)) paths.push(path);
    }
  }
  return paths;
}

/** The page area a screen of `size` leaves the page: less its top bar and its navigation (§4
 * item 7). A screen below 600 px wide or 480 px high is a phone display: its navigation is in the
 * menu, so the page has the full width, and below the top bar's row, which a screen with
 * navigation and no top bar has as a strip of the menu button (§4 item 11). */
export function pageArea(size: [number, number], screen: ScreenModel): [number, number] {
  if (isPhoneSize(size[0], size[1])) {
    const bar = screen.topBar || (screen.navigation !== undefined && screen.navigation !== "none");
    return [size[0], size[1] - (bar ? TOP_BAR_HEIGHT : 0)];
  }
  const side = screen.navigation === "side" ? SIDE_BAR_WIDTH : 0;
  const above = (screen.topBar ? TOP_BAR_HEIGHT : 0) + (screen.navigation === "tabs" ? TABS_HEIGHT : 0);
  return [size[0] - side, size[1] - above];
}
