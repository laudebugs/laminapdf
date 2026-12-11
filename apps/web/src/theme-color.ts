// The browser's own bar follows the reader's (design language §2.9): a `theme-color` meta tag kept
// equal to the top bar's colour, the palette's `ground`, as the mode, the palette or the device's
// light or dark changes. A phone browser's toolbar and an installed app's title bar read it. Until
// this runs, index.html's two tags, one per device mode, give Paper's ground (plugins/pwa.ts).

/** The meta tags the browser reads for its bar's colour. */
const SELECTOR = 'meta[name="theme-color"]';

/**
 * Keeps `doc`'s `theme-color` equal to its root's `--paper-ground`, replacing index.html's tags
 * for each device mode with one that follows the reader's own mode and palette.
 * @returns A function that stops following.
 */
export function followThemeColor(doc: Document, win: Window): () => void {
  for (const tag of doc.head.querySelectorAll(SELECTOR)) tag.remove();
  const meta = doc.createElement("meta");
  meta.name = "theme-color";
  doc.head.append(meta);
  const update = () => {
    const ground = win.getComputedStyle(doc.documentElement).getPropertyValue("--paper-ground").trim();
    if (ground !== "" && meta.content !== ground) meta.content = ground;
  };
  update();
  // The reader's mode and palette are attributes on the root (applyAppearance); with no mode
  // chosen, the tokens follow the device's light or dark.
  const attributes = new MutationObserver(update);
  attributes.observe(doc.documentElement, { attributes: true, attributeFilter: ["data-theme", "data-palette"] });
  const deviceMode = win.matchMedia("(prefers-color-scheme: dark)");
  deviceMode.addEventListener("change", update);
  // The stylesheet may still be loading when this first runs.
  win.addEventListener("load", update, { once: true });
  return () => {
    attributes.disconnect();
    deviceMode.removeEventListener("change", update);
    win.removeEventListener("load", update);
  };
}
