// Settings › Transparency (macOS): the bars' translucency from the choice and macOS's Reduce
// transparency, and following that setting through the main process.
import { describe, expect, it } from "vitest";
import type { DesktopShell } from "./engine/desktop-engine-client.ts";
import {
  followSystemTransparency,
  isTranslucent,
  markTranslucent,
  REDUCE_TRANSPARENCY_EVENT,
  type SystemTransparency,
} from "./transparency.ts";

describe("isTranslucent", () => {
  it("follows Reduce transparency for Match this device", () => {
    expect([isTranslucent("system", "full"), isTranslucent("system", "reduced")]).toEqual([true, false]);
  });

  it("is translucent for On and solid for Off, whatever Reduce transparency says", () => {
    expect([isTranslucent("on", "full"), isTranslucent("on", "reduced")]).toEqual([true, true]);
    expect([isTranslucent("off", "full"), isTranslucent("off", "reduced")]).toEqual([false, false]);
  });

  it("stays solid without the material behind the window, or until Rust says it is there", () => {
    expect(["system", "on", "off"].map((choice) => isTranslucent(choice as "on", "absent"))).toEqual([
      false,
      false,
      false,
    ]);
    expect(isTranslucent("on", "unread")).toBe(false);
  });
});

describe("markTranslucent", () => {
  it("sets the root's data-translucent while the bars are translucent, and removes it when solid", () => {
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

/** A shell in Node whose `system_transparency` answers `firstReading`, and the event's handler. */
function fakeShell(firstReading: Promise<boolean | null>) {
  const heard: { handler?: (reduces: boolean) => void; stopped: boolean } = { stopped: false };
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
  // followSystemTransparency reads only these parts of the shell.
  return { shell: shell as unknown as DesktopShell, heard };
}

/** Past every step of the reading's chain: a task, not a microtask, later. */
const settled = () => new Promise((resolve) => setTimeout(resolve));

describe("followSystemTransparency", () => {
  it("tells the first reading, then each change", async () => {
    const { shell, heard } = fakeShell(Promise.resolve(false));
    const seen: SystemTransparency[] = [];
    followSystemTransparency(shell, (system) => seen.push(system));
    await settled();
    heard.handler?.(true);
    expect(seen).toEqual(["full", "reduced"]);
  });

  it("keeps a change heard before the first reading's answer, as it is newer", async () => {
    let answer: (reduces: boolean) => void = () => {};
    const { shell, heard } = fakeShell(new Promise((resolve) => (answer = resolve)));
    const seen: SystemTransparency[] = [];
    followSystemTransparency(shell, (system) => seen.push(system));
    await expect.poll(() => heard.handler).toBeDefined();
    heard.handler?.(true);
    answer(false);
    await settled();
    expect(seen).toEqual(["reduced"]);
  });

  it("says the material is absent where Rust answers null (off macOS)", async () => {
    const { shell } = fakeShell(Promise.resolve(null));
    const seen: SystemTransparency[] = [];
    followSystemTransparency(shell, (system) => seen.push(system));
    await settled();
    expect(seen).toEqual(["absent"]);
  });

  it("stops listening when stopped, and drops a reading that answers after", async () => {
    let answer: (reduces: boolean) => void = () => {};
    const { shell, heard } = fakeShell(new Promise((resolve) => (answer = resolve)));
    const seen: SystemTransparency[] = [];
    const stop = followSystemTransparency(shell, (system) => seen.push(system));
    await expect.poll(() => heard.handler).toBeDefined();
    stop();
    answer(false);
    await settled();
    expect([heard.stopped, seen]).toEqual([true, []]);
  });
});
