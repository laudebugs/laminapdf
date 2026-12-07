// The navigation and attachment panels in the desktop app: a file attached through the Attachments
// tab in Organise, saved in place, reopened and listed, saved out to disk byte for byte, and
// deleted again; a file attached and kept through an engine restart; the initial view set through
// File ▸ Initial view…, saved, read back from the file and in the dialog after the file is
// reopened; and a certified file asking before a save that would break its certification. Each test
// edits a copy of a fixture. An attached file and a save-out go through the main process, which
// reads and writes them: the e2e build takes the queued path in place of the native dialog.
import { copyFileSync, mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import {
  closeAll,
  fixture,
  focusWindow,
  invoke,
  killEngine,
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

/**
 * Leaves the window as the other scenarios expect it: in Read, with the sidebar closed (its state is
 * kept for the window, so the next scenario's pages would otherwise open beside it, in the mode).
 */
async function leaveAsFound(): Promise<void> {
  await browser.keys("Escape");
  if (await $("button=Choose a file").isExisting()) return;
  const read = $("aria/Read");
  if (await read.isExisting()) await read.click();
  await showSidebar(false);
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

/** What the window shows when a scenario is stuck: the edit session's calls, and any message or dialog. */
async function seen(): Promise<string> {
  return browser.execute(() => {
    const texts = [...globalThis.document.querySelectorAll('[role="status"], [role="alert"], [role="dialog"]')].map(
      (e) => (e.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 200),
    );
    return JSON.stringify({
      trace: globalThis.__laminaE2e?.trace(),
      unsaved: globalThis.__laminaE2e?.unsaved(),
      texts,
    });
  });
}

/** The row of the attachments list that names `attached`: the list's rows are options, not links. */
const row = () => $('[role="option"]*=exceptions.toml');

/** Waits for the list to show (or, with `shown` false, no longer show) `attached`; says what the window shows if not. */
async function listed(why: string, shown = true): Promise<void> {
  try {
    await row().waitForExist({ reverse: !shown });
  } catch (error) {
    throw new Error(`${why}: ${String(error)}: ${await seen()}`);
  }
}

/** Switches to Organise and attaches `attached` through the Attachments tab's Add file…. */
async function attachInOrganise(): Promise<void> {
  await $("aria/Organise").click();
  await showSidebar(true);
  await tab("Attachments").click();
  await queuePick(attached);
  await $("button=Add file…").click();
  await listed("the attached file isn't listed");
}

/** Deletes `attached` in Organise, saves, and reopens `path`: the attachments the engine then reads. */
async function deleteAndReopen(path: string): Promise<unknown> {
  await $("aria/Organise").click();
  await row().click();
  await $("button=Delete attachment").click();
  await listed("the deleted attachment is still listed", false);
  await saveInPlace();
  await closeAll();
  await openAndWait(path);
  const files = await invoke("attachments", { doc: await browser.execute(() => globalThis.__laminaE2e?.doc()) });
  // The commands answer the engine's JSON as text.
  return JSON.parse(files as string);
}

describe("attached files", () => {
  before(() => {
    mkdirSync(dir, { recursive: true });
  });

  beforeEach(async () => {
    await closeAll();
  });

  afterEach(leaveAsFound);

  it("[cap J.05 desktop round-trip] [cap M.09 desktop round-trip] attaches a file in Organise, saves it in place, lists it once reopened, saves it out byte for byte and deletes it", async () => {
    const path = copyOf("golden", "metadata.pdf");
    await openAndWait(path);
    await attachInOrganise();
    await saveInPlace();
    // The catalog names the file as associated with the document (/AF).
    expect(readFileSync(path).toString("latin1")).toContain("/AF");
    // Reopened, the file lists it in Read, where the tab shows for a file that has attachments.
    await closeAll();
    await openAndWait(path);
    await showSidebar(true);
    await tab("Attachments").click();
    await listed("the reopened file doesn't list its attachment");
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
    // Deleted in Organise and saved, the file lists no attachment once reopened again.
    expect(await deleteAndReopen(path)).toEqual([]);
  });

  it("keeps a file attached in Organise through an engine restart, and saves it", async () => {
    const path = copyOf("golden", "metadata.pdf");
    await openAndWait(path);
    await attachInOrganise();
    // The restarted engine is given the file again before the attach is made again in it.
    await killEngine();
    await listed("the attached file isn't listed after the restart");
    await saveInPlace();
    expect(readFileSync(path).toString("latin1")).toContain("/AF");
  });

  // Today's behaviour, not the plan's: an attach on a certified file applies and the save asks
  // (E3 plan §6 wants the banner before the attach applies, as the web should too). When that
  // changes, this scenario changes with it; what it keeps is that Cancel leaves the file as it was.
  it("asks before a save that would break a certification, and keeps the file as it was when the person cancels", async () => {
    const path = copyOf("signed", "certified-p3.pdf");
    const before = readFileSync(path);
    await openAndWait(path);
    await attachInOrganise();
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

  afterEach(leaveAsFound);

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
    // The engine reads the layout back from the saved file, however the save wrote it.
    await closeAll();
    await openAndWait(path);
    const opening = JSON.parse(
      (await invoke("initial_view", { doc: await browser.execute(() => globalThis.__laminaE2e?.doc()) })) as string,
    ) as { pageLayout?: string };
    expect(opening.pageLayout).toBe("twoPageLeft");
    await focusWindow();
    await menuClick("cmd:organise.initial-view");
    const reopened = $('[role="dialog"]');
    await reopened.waitForDisplayed({ timeoutMsg: "Initial view… didn't open again" });
    expect(await reopened.$('input[value="twoPageLeft"]').isSelected()).toBe(true);
  });
});
