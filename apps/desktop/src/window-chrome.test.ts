// The macOS overlay title bar: which presses drag the window, and the translucent bars following
// Reduce transparency. The bars' alpha is test/window-bars-alpha.test.ts's.
import { describe, expect, it } from "vitest";
import type { DesktopShell } from "./engine/desktop-engine-client.ts";
import { dragsWindow, markTranslucent, REDUCE_TRANSPARENCY_EVENT, watchMacChrome } from "./window-chrome.ts";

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

describe("the translucent bars", () => {
  it("turn solid while Reduce transparency is on, and translucent again once it is off", () => {
    const attributes = new Map<string, string>();
    const root = {
      setAttribute: (name: string, value: string) => attributes.set(name, value),
      removeAttribute: (name: string) => attributes.delete(name),
    };
    markTranslucent(root, true);
    expect(attributes.has("data-translucent")).toBe(true);
    markTranslucent(root, false);
    expect(attributes.has("data-translucent")).toBe(false);
  });
});

/** A macOS window and its shell, in Node: the root's attributes, the document's listeners, and Rust's answers. */
function fakeWindow(firstReading: Promise<boolean>) {
  const attributes = new Map<string, string>();
  const listeners = new Set<string>();
  const heard: { handler?: (reduces: boolean) => void; stopped: boolean } = { stopped: false };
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
  const shell = {
    invoke: (command: string) =>
      command === "system_transparency" ? firstReading : Promise.reject(new Error(`unexpected ${command}`)),
    listen: (event: string, handler: (reduces: boolean) => void) => {
      if (event === REDUCE_TRANSPARENCY_EVENT) heard.handler = handler;
      return Promise.resolve(() => {
        heard.stopped = true;
      });
    },
  };
  // watchMacChrome reads only these parts of the window and the shell.
  const stop = watchMacChrome(view as unknown as Window, shell as unknown as DesktopShell);
  return { attributes, listeners, heard, stop };
}

describe("watchMacChrome", () => {
  it("keeps a change heard before the first reading's answer, as it is newer", async () => {
    let answer: (reduces: boolean) => void = () => {};
    const { attributes, heard } = fakeWindow(new Promise((resolve) => (answer = resolve)));
    await expect.poll(() => heard.handler).toBeDefined();
    heard.handler?.(true);
    answer(false);
    // Past every step of the reading's chain: a task, not a microtask, later.
    await new Promise((resolve) => setTimeout(resolve));
    expect(attributes.has("data-translucent")).toBe(false);
  });

  it("gives back the root's attributes, the document's listeners and the event's when stopped", async () => {
    const { attributes, listeners, heard, stop } = fakeWindow(Promise.resolve(false));
    await expect.poll(() => attributes.has("data-translucent")).toBe(true);
    expect([attributes.get("data-title-bar"), [...listeners].sort()]).toEqual(["overlay", ["mousedown", "mouseup"]]);
    stop();
    expect([attributes.size, listeners.size, heard.stopped]).toEqual([0, 0, true]);
  });
});
