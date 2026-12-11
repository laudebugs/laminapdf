// The macOS window's own title bar is gone (src-tauri's chrome.rs): its buttons sit in the
// topmost bar the webview draws, the tab strip or, with no document open, the top bar. That bar
// moves the window as a title bar would: a press on its empty parts drags it, and a double-click
// does what the user's setting says (zoom, minimize or nothing), which Rust reads. Tauri's own drag
// regions zoom on every double-click whatever the setting, so the webview handles both itself.
// The root's `data-title-bar="overlay"` makes room for the buttons (app.css).
//
// The window is translucent: the tab strip, the top bar and the rail paint the palette's ground at
// partial alpha over the macOS material while the root carries `data-translucent`. With Reduce
// transparency on they paint it solid; WKWebView doesn't report `prefers-reduced-transparency`,
// so Rust reads the setting and says when it changes.

import type { DesktopShell } from "./engine/desktop-engine-client.ts";

/** Reduce transparency changed (src-tauri/src/chrome.rs): carries whether it is on. */
export const TRANSPARENCY_EVENT = "chrome://reduce-transparency";

/** The bars that stand in for the title bar: the tab strip, and the top bar. */
const TITLE_BARS = ".paper-document-tabs, .paper-top-bar";

/** Anything a press acts on, which never drags the window: Tauri's list of clickable elements. */
const CONTROLS = [
  "a",
  "button",
  "input",
  "label",
  "select",
  "summary",
  "textarea",
  '[contenteditable]:not([contenteditable="false"])',
  '[tabindex]:not([tabindex="-1"])',
  ...["button", "checkbox", "link", "menuitem", "option", "radio", "switch", "tab"].map((role) => `[role="${role}"]`),
].join(", ");

/** What a press lands on: an element, which `closest` walks up from. */
interface Pressed {
  closest(selectors: string): unknown;
}

/** Whether a press on `target` drags the window: it is in a title bar, and on no control. */
export function dragsWindow(target: EventTarget | null): boolean {
  if (target === null || !("closest" in target)) return false;
  const pressed = target as Pressed;
  return pressed.closest(TITLE_BARS) !== null && pressed.closest(CONTROLS) === null;
}

/** The root's attributes the chrome's styles read. */
interface Root {
  setAttribute(name: string, value: string): void;
  removeAttribute(name: string): void;
}

/** Marks `root` translucent, unless the system reduces transparency. */
export function showTransparency(root: Root, reducesTransparency: boolean): void {
  if (reducesTransparency) root.removeAttribute("data-translucent");
  else root.setAttribute("data-translucent", "");
}

/**
 * Starts the overlay title bar and the translucent bars in `view`, a macOS window. Until Rust says
 * whether Reduce transparency is on, the bars are solid.
 * @returns A function that stops both.
 */
export function watchMacChrome(view: Window, shell: DesktopShell): () => void {
  const root = view.document.documentElement;
  root.setAttribute("data-title-bar", "overlay");
  const press = (event: MouseEvent) => {
    // A double-click's second press waits for its release, as a native title bar's does.
    if (event.button !== 0 || event.detail !== 1 || !dragsWindow(event.target)) return;
    // No focus moves and no text is selected: the press belongs to the window.
    event.preventDefault();
    shell.invoke("plugin:window|start_dragging").catch(reportFailure("drag the window"));
  };
  const release = (event: MouseEvent) => {
    if (event.button !== 0 || event.detail !== 2 || !dragsWindow(event.target)) return;
    shell.invoke("title_bar_double_click").catch(reportFailure("act on the title bar's double-click"));
  };
  view.document.addEventListener("mousedown", press);
  view.document.addEventListener("mouseup", release);

  let stopped = false;
  let changed = false;
  let unlisten: (() => void) | undefined;
  const show = (reduces: boolean) => {
    if (!stopped) showTransparency(root, reduces);
  };
  // A change heard before the first reading's answer is newer than it.
  const showFirst = (reduces: boolean) => {
    if (!changed) show(reduces);
  };
  const showChange = (reduces: boolean) => {
    changed = true;
    show(reduces);
  };
  shell.invoke<boolean>("system_transparency").then(showFirst, reportFailure("read Reduce transparency"));
  shell.listen<boolean>(TRANSPARENCY_EVENT, showChange).then((stop) => {
    if (stopped) stop();
    else unlisten = stop;
  }, reportFailure("follow Reduce transparency"));

  return () => {
    stopped = true;
    unlisten?.();
    view.document.removeEventListener("mousedown", press);
    view.document.removeEventListener("mouseup", release);
    root.removeAttribute("data-title-bar");
    root.removeAttribute("data-translucent");
  };
}

/** Logs a failed call: the window still works, with a bar that doesn't drag or stays solid. */
function reportFailure(what: string): (error: unknown) => void {
  return (error) => console.error(`could not ${what}`, error);
}
