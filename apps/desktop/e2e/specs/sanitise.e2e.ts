// Sanitise document… in the desktop app (Paper G07): File ▸ Sanitise document… opens the dialog over
// what the engine's preview finds in hidden-everything.pdf; Everything removes it all as one step,
// hidden content included, and the report docks beside the page with what went and what the scan
// after the removal found. Saved in place and opened again, the file has nothing hidden left to
// remove. The test edits a copy of the fixture, which the test process reads as it is on disk.
import { copyFileSync, mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { closeAll, fixture, focusWindow, menuClick, openAndWait } from "../app.ts";
import { workingCopies } from "../paths.ts";

const dir = join(workingCopies, "sanitise");

/** Opens Sanitise document… from the File menu and waits for what the file holds. */
async function openDialog(): Promise<ReturnType<typeof $>> {
  await focusWindow();
  await menuClick("cmd:security.sanitise");
  const dialog = $('[role="dialog"]');
  await dialog.waitForDisplayed({ timeoutMsg: "Sanitise document… didn't open" });
  await browser.waitUntil(async () => !(await dialog.getText()).includes("Looking through the file"), {
    timeout: 20_000,
    timeoutMsg: "the preview didn't answer",
  });
  return dialog;
}

/**
 * Chooses `value` in the dialog's native select. The embedded WebDriver server clicks an element
 * with the DOM's `click()`, which doesn't select an `<option>`, so `selectByAttribute` changed
 * nothing: this sets the value and fires the `change` event a person's choice fires.
 */
async function choosePreset(value: string): Promise<void> {
  await browser.execute((wanted: string) => {
    const select = globalThis.document.querySelector<HTMLSelectElement>('[role="dialog"] select');
    if (select === null) throw new Error("the dialog has no Preset select");
    select.value = wanted;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  }, value);
}

/** Each row of the dialog's checklist: its name, whether it is ticked, its words and its count. */
async function rows(): Promise<{ name: string; ticked: boolean; detail: string; count: string }[]> {
  return browser.execute(() =>
    [...globalThis.document.querySelectorAll('[role="dialog"] .paper-sanitise-row')].map((row) => ({
      name: row.querySelector(".paper-sanitise-name")?.textContent ?? "",
      ticked: row.querySelector<HTMLInputElement>('input[type="checkbox"]')?.checked ?? false,
      detail: row.querySelector(".paper-sanitise-detail")?.textContent ?? "",
      count: row.querySelector(".paper-sanitise-count")?.textContent ?? "",
    })),
  );
}

/** Fails with `what` and the words on screen, so a CI log says which step broke. */
function check(ok: boolean, what: string, shown: string): void {
  if (!ok) throw new Error(`${what}; the screen shows: ${shown}`);
}

/** Chooses Everything and checks it ticked every row, the comments included. */
async function chooseEverything(dialog: ReturnType<typeof $>): Promise<void> {
  await choosePreset("everything");
  const value = await dialog.$("select").getValue();
  check(value === "everything", `the Preset select shows ${value}, not everything`, await dialog.getText());
  const ticks = await rows();
  for (const name of ["Comments and markup", "Hidden layers and off-page content", "Attachments"]) {
    check(
      ticks.some((row) => row.name === name && row.ticked),
      `Everything didn't tick ${name} (${JSON.stringify(ticks)})`,
      await dialog.getText(),
    );
  }
}

/** Removes what is ticked and returns the docked report's words, checked for its sections. */
async function removeAndReport(dialog: ReturnType<typeof $>): Promise<string> {
  const remove = dialog.$("button*=Remove");
  // The button counts once the ticks' preview answers (150 ms after they rest, then the engine).
  await browser.waitUntil(async () => /^Remove \d+ items$/.test(await remove.getText()) && (await remove.isEnabled()), {
    timeout: 20_000,
    timeoutMsg: "the Remove button never counted the items",
  });
  await remove.click();
  await dialog.waitForDisplayed({ reverse: true, timeout: 30_000 });
  const report = $("aside[aria-labelledby]");
  await report.waitForDisplayed({ timeoutMsg: "the report didn't dock" });
  const text = await report.getText();
  expect(text).toContain("Sanitise report");
  expect(text).toContain("A scan after removal found nothing left in the removed categories.");
  // A section for each category removed: the comments, and hidden content, which the engine
  // removes by editing page content.
  for (const name of ["Comments and markup", "Hidden layers and off-page content"]) {
    check(await report.$(`h3*=${name}`).isExisting(), `the report has no ${name} section`, text);
  }
  return text;
}

/** Saves in place and checks the file on disk holds none of the fixture's markers. */
async function saveWithoutMarkers(path: string, report: string): Promise<void> {
  await focusWindow();
  await menuClick("cmd:file.save");
  await browser.waitUntil(async () => (await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)) === 0, {
    timeout: 20_000,
    timeoutMsg: "the sanitised file wasn't saved",
  });
  const markers =
    readFileSync(path)
      .toString("latin1")
      .match(/SENTINEL-[A-Z]+-7f3a/g) ?? [];
  check(markers.length === 0, `the saved file still holds ${[...new Set(markers)].join(", ")}`, report);
}

describe("sanitise", () => {
  before(() => {
    mkdirSync(dir, { recursive: true });
  });

  beforeEach(async () => {
    await closeAll();
  });

  it("[cap G.08 desktop round-trip] [cap G.09 desktop round-trip] [cap G.10 desktop round-trip] [cap G.13 desktop write] removes everything hidden-everything.pdf hides, hidden content included, reports it, saves in place, and finds nothing left once reopened", async () => {
    const path = join(dir, "hidden-everything.pdf");
    copyFileSync(fixture("fixtures", "sanitise", "hidden-everything.pdf"), path);
    await openAndWait(path);
    const dialog = await openDialog();
    await chooseEverything(dialog);
    const report = await removeAndReport(dialog);
    await saveWithoutMarkers(path, report);
    await closeAll();
    await openAndWait(path);
    const again = await openDialog();
    // Opened again, the file has nothing hidden left to remove: no row, the comments included.
    const words = await again.getText();
    const left = await rows();
    check(left.length === 0, `rows still listed: ${JSON.stringify(left)}`, words);
    check(words.includes("Nothing hidden to remove"), "the dialog doesn't say Nothing hidden to remove", words);
    check(!words.includes("Can’t be removed"), "a row says it can't be removed", words);
  });
});
