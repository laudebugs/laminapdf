// The navigation and attachment panels in the desktop app (E3k): a file attached through the
// Attachments tab in Organise, saved in place, reopened and listed, and saved out to disk byte for
// byte; the initial view set through File ▸ Initial view…, saved, read back from the file and in the
// dialog after the file is reopened; and a certified file asking before a save that would break its
// certification. Each test edits a copy of a fixture. An attached file and a save-out go through the
// main process, which reads and writes them: the e2e build takes the queued path in place of the
// native dialog.
import { copyFileSync, mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import {
  closeAll,
  fixture,
  focusWindow,
  invoke,
  menuClick,
  menuSnapshot,
  openAndWait,
  queuePick,
  waitForMenus,
} from "../app.ts";
import { workingCopies } from "../paths.ts";

const dir = join(workingCopies, "navigation");
/** The file attached: any file of the repository's fixtures, small. */
const attached = fixture("fixtures", "corpus", "exceptions.toml");
const TOGGLE = "cmd:view.toggle-sidebar";
const TICKED = /Show or hide sidebar ✓\s+<cmd:view\.toggle-sidebar>/;
const UNTICKED = /Show or hide sidebar ☐\s+<cmd:view\.toggle-sidebar>/;

/** A fresh copy of fixture `parts`, to edit and save. */
function copyOf(...parts: string[]): string {
  const name = parts[parts.length - 1] ?? "copy.pdf";
  const path = join(dir, name);
  copyFileSync(fixture("fixtures", ...parts), path);
  return path;
}

/** The sidebar's tab named `name`. */
const tab = (name: string) => $(`.paper-tab*=${name}`);

/** Shows or hides the sidebar through View ▸ Show or hide sidebar, whichever state it was in. */
async function showSidebar(open: boolean): Promise<void> {
  const ticked = TICKED.test(await menuSnapshot());
  if (ticked !== open) await menuClick(TOGGLE);
  await waitForMenus(open ? TICKED : UNTICKED, `the sidebar didn't ${open ? "open" : "close"}`);
}

/** Saves the shown document in place and waits until its edits are saved. */
async function saveInPlace(): Promise<void> {
  await focusWindow();
  await menuClick("cmd:file.save");
  await browser.waitUntil(async () => (await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)) === 0, {
    timeout: 15_000,
    timeoutMsg: "the edit wasn't saved",
  });
}

describe("attached files", () => {
  before(() => {
    mkdirSync(dir, { recursive: true });
  });

  beforeEach(async () => {
    await closeAll();
  });

  it("[cap J.05 desktop round-trip] [cap M.09 desktop round-trip] attaches a file in Organise, saves it in place, lists it once reopened and saves it out byte for byte", async () => {
    const path = copyOf("golden", "metadata.pdf");
    await openAndWait(path);
    await $("aria/Organise").click();
    await showSidebar(true);
    await tab("Attachments").click();
    await queuePick(attached);
    await $("button=Add file…").click();
    await $("*=exceptions.toml").waitForDisplayed({ timeoutMsg: "the attached file isn't listed" });
    await saveInPlace();
    // Reopened, the file lists it in Read, where the tab shows for a file that has attachments.
    await closeAll();
    await openAndWait(path);
    await showSidebar(true);
    await tab("Attachments").click();
    await $("*=exceptions.toml").waitForDisplayed({ timeoutMsg: "the reopened file doesn't list its attachment" });
    // Saved out, the bytes are the file's as attached.
    const out = join(dir, "saved-out.toml");
    await invoke("e2e_queue_save_as", { path: out });
    await $("button=Save to disk…").click();
    await browser.waitUntil(
      () => {
        try {
          return readFileSync(out).equals(readFileSync(attached));
        } catch {
          return false;
        }
      },
      { timeout: 15_000, timeoutMsg: "the file saved out isn't the file that was attached" },
    );
  });

  it("asks before a save that would break a certification, and keeps the file as it was when the person cancels", async () => {
    const path = copyOf("signed", "certified-p3.pdf");
    const before = readFileSync(path);
    await openAndWait(path);
    await $("aria/Organise").click();
    await showSidebar(true);
    await tab("Attachments").click();
    await queuePick(attached);
    await $("button=Add file…").click();
    await $("*=exceptions.toml").waitForDisplayed({ timeoutMsg: "the attached file isn't listed" });
    await focusWindow();
    await menuClick("cmd:file.save");
    const ask = $("[role=alertdialog]");
    await ask.waitForDisplayed({ timeoutMsg: "no question about the certification" });
    expect(await ask.getText()).toContain("certification");
    await ask.$("button=Cancel").click();
    await ask.waitForDisplayed({ reverse: true });
    expect(readFileSync(path).equals(before)).toBe(true);
  });
});

describe("the initial view", () => {
  beforeEach(async () => {
    await closeAll();
  });

  it("[cap I.06 desktop round-trip] sets the page layout through Initial view…, saves it in place and reads it back once reopened", async () => {
    const path = copyOf("golden", "links-and-outlines.pdf");
    await openAndWait(path);
    await focusWindow();
    await menuClick("cmd:organise.initial-view");
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed({ timeoutMsg: "Initial view… didn't open" });
    await dialog.$("label*=Two pages side by side").click();
    await dialog.$("button=Apply").click();
    await dialog.waitForDisplayed({ reverse: true });
    await saveInPlace();
    // The file states the layout; the app shows it again once reopened.
    expect(readFileSync(path).toString("latin1")).toMatch(/\/PageLayout\s*\/TwoPageLeft/);
    await closeAll();
    await openAndWait(path);
    await focusWindow();
    await menuClick("cmd:organise.initial-view");
    const reopened = $('[role="dialog"]');
    await reopened.waitForDisplayed({ timeoutMsg: "Initial view… didn't open again" });
    expect(await reopened.$('input[value="twoPageLeft"]').isSelected()).toBe(true);
  });
});
