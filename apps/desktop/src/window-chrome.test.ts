// The macOS overlay title bar: which presses drag the window. The bars' translucency is
// transparency.test.ts's, their alpha test/window-bars-alpha.test.ts's.
import { describe, expect, it } from "vitest";
import type { DesktopShell } from "./engine/desktop-engine-client.ts";
import { dragsWindow, watchMacChrome } from "./window-chrome.ts";

/**
 * What a press lands on, for `dragsWindow`, in Node with no DOM: each entry is the selectors (from
 * window-chrome.ts's title bars and controls) that one element matches, the pressed one first and
 * then its ancestors, and `closest` finds the first element matching any of the selectors asked.
 */
function pressedOn(...selectorsPerElement: string[][]): EventTarget {
  const target = {
    closest: (selectors: string) => {
      const wanted = selectors.split(",").map((selector) => selector.trim());
      return selectorsPerElement.find((matched) => matched.some((selector) => wanted.includes(selector))) ?? null;
    },
  };
  // dragsWindow reads only `closest`.
  return target as unknown as EventTarget;
}

describe("the overlay title bar", () => {
  it("drags the window from the tab strip's and the top bar's empty parts", () => {
    expect(dragsWindow(pressedOn([], [".paper-document-tabs"]))).toBe(true);
    expect(dragsWindow(pressedOn([], [".paper-top-bar"]))).toBe(true);
  });

  it("leaves tabs, buttons and fields to their own presses", () => {
    expect(dragsWindow(pressedOn(['[role="tab"]'], [".paper-document-tabs"]))).toBe(false);
    expect(dragsWindow(pressedOn([], ["button"], [".paper-top-bar"]))).toBe(false);
    expect(dragsWindow(pressedOn(["input"], [".paper-top-bar"]))).toBe(false);
  });

  it("never drags from the page or the panels", () => {
    expect(dragsWindow(pressedOn([], [".paper-reader-canvas"]))).toBe(false);
    expect(dragsWindow(null)).toBe(false);
  });
});

/** A macOS window and its shell, in Node: the root's attributes and the document's listeners. */
function fakeWindow() {
  const attributes = new Map<string, string>();
  const listeners = new Set<string>();
  const view = {
    document: {
      documentElement: {
        setAttribute: (name: string, value: string) => attributes.set(name, value),
        removeAttribute: (name: string) => attributes.delete(name),
      },
      addEventListener: (type: string) => listeners.add(type),
      removeEventListener: (type: string) => listeners.delete(type),
    },
  };
  const shell = { invoke: () => Promise.reject(new Error("no command runs until a press")) };
  // watchMacChrome reads only these parts of the window and the shell.
  const stop = watchMacChrome(view as unknown as Window, shell as unknown as DesktopShell);
  return { attributes, listeners, stop };
}

describe("watchMacChrome", () => {
  it("gives back the root's attribute and the document's listeners when stopped", () => {
    const { attributes, listeners, stop } = fakeWindow();
    expect([attributes.get("data-title-bar"), [...listeners].sort()]).toEqual(["overlay", ["mousedown", "mouseup"]]);
    stop();
    expect([attributes.size, listeners.size]).toEqual([0, 0]);
  });
});
