// Sets the stored mode (`theme`), palette, accent and motion on the document element before the
// first paint, so a dark or Forest reader never flashes the default look. A `high-contrast` theme,
// stored before the palettes, is the High contrast palette in the device's mode. A classic script loaded from this origin
// (the CSP allows no inline script); src/settings.tsx keeps the same key and applies the same
// attributes once the app runs.
(() => {
  // biome-ignore lint/style/noRestrictedGlobals: runs before the app, with nothing but the page
  const root = document.documentElement;
  let stored = {};
  try {
    // biome-ignore lint/style/noRestrictedGlobals: as above; src/settings.tsx writes this key
    stored = JSON.parse(localStorage.getItem("lamina.appearance") ?? "{}") ?? {};
  } catch {
    // Storage blocked or a damaged entry: the default look.
  }
  if (["light", "dark"].includes(stored.theme)) root.setAttribute("data-theme", stored.theme);
  const palette = stored.theme === "high-contrast" ? "high-contrast" : stored.palette;
  if (["clay", "plum", "amethyst", "forest", "high-contrast"].includes(palette)) {
    root.setAttribute("data-palette", palette);
  }
  root.setAttribute("data-accent", ["teal", "blue", "plum", "green"].includes(stored.accent) ? stored.accent : "teal");
  if (stored.motion === "reduce") root.setAttribute("data-motion", "reduce");
})();
