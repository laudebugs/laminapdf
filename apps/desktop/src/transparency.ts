// Settings › Appearance and accessibility › Transparency (macOS): whether the tab strip, the top
// bar and the rail let the desktop show through. The window lies over the sidebar material
// (src-tauri's chrome.rs); the bars paint the palette's ground at partial alpha while the root
// carries `data-translucent`, and solid without it (app.css). "Match this device" follows macOS's
// Reduce transparency, which Rust reads and watches because WKWebView doesn't report
// `prefers-reduced-transparency`; On and Off decide whatever it says. Off macOS the window has no
// material behind it, so the bars stay solid and Settings doesn't offer the choice.

import { useEffect, useState } from "react";
import type { DesktopShell } from "./engine/desktop-engine-client.ts";

/** Settings › Transparency's choices, in the order it shows them (`Transparency` in src-tauri/src/prefs.rs). */
export const TRANSPARENCIES = ["system", "on", "off"] as const;
/** A Transparency choice. */
export type Transparency = (typeof TRANSPARENCIES)[number];

/** Reduce transparency changed (src-tauri/src/chrome.rs): carries whether it is on. */
export const REDUCE_TRANSPARENCY_EVENT = "chrome://reduce-transparency";

/**
 * What the window knows of macOS's Reduce transparency: `unread` until Rust answers, `absent` off
 * macOS (no material behind the window), `reduced` while Reduce transparency is on, and `full`
 * while it is off.
 */
export type SystemTransparency = "unread" | "absent" | "reduced" | "full";

/** What macOS's Reduce transparency says, where the window has the material behind it. */
export type MaterialTransparency = Extract<SystemTransparency, "reduced" | "full">;

/** Whether the material lies behind the window, known from Rust's answer: only on macOS. */
export function hasMaterial(system: SystemTransparency): system is MaterialTransparency {
  return system === "reduced" || system === "full";
}

/**
 * Whether the bars are translucent. Never without the material behind the window, nor before Rust
 * says it is there: until then they stay solid, so a Windows or Linux window never shows through.
 */
export function isTranslucent(choice: Transparency, system: SystemTransparency): boolean {
  if (!hasMaterial(system)) return false;
  if (choice === "system") return system === "full";
  return choice === "on";
}

/** The root's attributes the bars' styles read. */
interface Root {
  setAttribute(name: string, value: string): void;
  removeAttribute(name: string): void;
}

/** Marks `root` translucent, or solid. */
export function markTranslucent(root: Root, translucent: boolean): void {
  if (translucent) root.setAttribute("data-translucent", "");
  else root.removeAttribute("data-translucent");
}

/** Rust's answer to `system_transparency`: whether Reduce transparency is on, `null` off macOS. */
function fromReading(reduces: boolean | null): SystemTransparency {
  if (reduces === null) return "absent";
  return reduces ? "reduced" : "full";
}

/**
 * Follows macOS's Reduce transparency through the main process: reads it once, then hears each
 * change, telling `show` each time. A change heard before the first reading's answer is kept, as
 * it is newer.
 * @returns A function that stops following.
 */
export function followSystemTransparency(shell: DesktopShell, show: (system: SystemTransparency) => void): () => void {
  let stopped = false;
  let heardChange = false;
  let unlisten: (() => void) | undefined;
  const showChange = (reduces: boolean) => {
    heardChange = true;
    if (!stopped) show(fromReading(reduces));
  };
  const showFirst = (reduces: boolean | null) => {
    const isStale = stopped || heardChange;
    if (!isStale) show(fromReading(reduces));
  };
  // Listen first, then read: a change between Rust's reading and the listener's start would
  // otherwise be lost until the next one.
  shell
    .listen<boolean>(REDUCE_TRANSPARENCY_EVENT, showChange)
    .then((stop) => {
      if (stopped) stop();
      else unlisten = stop;
    }, reportFailure("follow Reduce transparency"))
    // Read even if listening failed: the first reading still sets the bars.
    .then(() => shell.invoke<boolean | null>("system_transparency"))
    .then(showFirst, reportFailure("read Reduce transparency"));
  return () => {
    stopped = true;
    unlisten?.();
  };
}

/** What the window knows of macOS's Reduce transparency, kept up to date; `absent` outside the shell. */
function useSystemTransparency(shell: DesktopShell | undefined): SystemTransparency {
  const [system, setSystem] = useState<SystemTransparency>(shell === undefined ? "absent" : "unread");
  useEffect(() => (shell === undefined ? undefined : followSystemTransparency(shell, setSystem)), [shell]);
  return system;
}

/**
 * Keeps the bars translucent or solid as `choice` and macOS's Reduce transparency say, through
 * the root's `data-translucent`.
 * @returns What the window knows of Reduce transparency, for Settings to offer the choice only
 *   where the window shows through.
 */
export function useTranslucentBarsAndSystem(shell: DesktopShell | undefined, choice: Transparency): SystemTransparency {
  const system = useSystemTransparency(shell);
  const translucent = isTranslucent(choice, system);
  useEffect(() => {
    const root = document.documentElement;
    markTranslucent(root, translucent);
    return () => markTranslucent(root, false);
  }, [translucent]);
  return system;
}

/** Logs a failed call: the bars stay as they are, solid until a reading arrives. */
function reportFailure(what: string): (error: unknown) => void {
  return (error) => console.error(`could not ${what}`, error);
}
