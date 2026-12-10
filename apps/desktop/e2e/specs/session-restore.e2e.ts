// The last session, second run (D4d): the app relaunched after session-save brings back both
// windows, the main one at its size, their tabs, and the moved tab at its page and zoom; a tab not
// shown opens when it is first shown; the setting session-save turned off is still off. Turning
// "Reopen last session" off deletes the session file.
import { existsSync, readFileSync } from "node:fs";
import { $, browser, expect } from "@wdio/globals";
import {
  focusWindow,
  menuClick,
  settingOn,
  shownTab,
  tabNames,
  toggleSetting,
  view,
  waitForSharp,
  waitForShown,
} from "../app.ts";
import { preferencesFile, sessionFile } from "../paths.ts";
import { type Expected, expected, MAIN_TABS, OTHER_TABS } from "../session.ts";

const measured = () => JSON.parse(readFileSync(expected, "utf8")) as Expected;

/** The setting the last launch turned off (session-save). */
const RELOAD = "Reload files that change on disk";

describe("the last session after a relaunch", () => {
  it("should bring back both windows and the main window's tabs", async () => {
    await browser.waitUntil(async () => (await browser.getWindowHandles()).length === 2, {
      timeoutMsg: "the second window didn't come back",
    });
    // WebDriver may start on either window: the main one is the one with the main tabs.
    await browser.waitUntil(
      async () => {
        for (const handle of await browser.getWindowHandles()) {
          await browser.switchToWindow(handle);
          if (JSON.stringify(await tabNames()) === JSON.stringify(MAIN_TABS)) return true;
        }
        return false;
      },
      { timeoutMsg: "the main window's tabs didn't come back" },
    );
    await waitForShown("hello.pdf");
  });

  it("should bring back the main window's size", async () => {
    const { width, height } = await browser.getWindowSize();
    const want = measured();
    expect([Math.abs(width - want.width) <= 2, Math.abs(height - want.height) <= 2]).toEqual([true, true]);
  });

  it("should show the other window's tab at its page and zoom", async () => {
    const main = await browser.getWindowHandle();
    const other = (await browser.getWindowHandles()).find((handle) => handle !== main) ?? main;
    await browser.switchToWindow(other);
    await waitForShown(OTHER_TABS[0] ?? "");
    await waitForSharp(1);
    const shown = await view();
    expect([shown.currentPage, shown.percent]).toEqual([1, measured().percent]);
    await browser.switchToWindow(main);
  });

  it("should open a tab not shown when it is first shown", async () => {
    await $('//*[@role="tab"][contains(., "invoice_from_json.pdf")]').click();
    await waitForShown("invoice_from_json.pdf");
    await browser.waitUntil(async () => (await view()).pageCount === 2, { timeoutMsg: "the tab didn't open" });
    expect(await shownTab()).toBe("invoice_from_json.pdf");
  });

  it("should delete the session file when Reopen last session is turned off", async () => {
    await toggleSetting("Reopen last session");
    await browser.waitUntil(() => !existsSync(sessionFile), { timeoutMsg: "session.json is still there" });
  });

  it("should keep the setting the last launch turned off in Settings", async () => {
    const saved = JSON.parse(readFileSync(preferencesFile, "utf8")) as { reloadOnChange?: boolean; theme?: string };
    const appliedTheme = await browser.execute(() => globalThis.document.documentElement.getAttribute("data-theme"));
    expect([saved.reloadOnChange, await settingOn(RELOAD), saved.theme, appliedTheme]).toEqual([
      false,
      false,
      "dark",
      "dark",
    ]);
    // On again, and back to Match this device, as the later runs expect.
    await toggleSetting(RELOAD);
    await focusWindow();
    await menuClick("cmd:view.theme=system");
    await browser.waitUntil(
      async () => {
        const applied = await browser.execute(() => globalThis.document.documentElement.getAttribute("data-theme"));
        const saved = existsSync(preferencesFile)
          ? (JSON.parse(readFileSync(preferencesFile, "utf8")) as { theme?: string }).theme
          : undefined;
        return applied === null && saved === "system";
      },
      { timeoutMsg: "didn't restore the Match this device mode on screen and disk" },
    );
  });
});
