// Protect document… and Remove protection… in the desktop app (Paper G06). File ▸ Protect
// document… protects a copy of a plain file with an open password, a permissions password and
// limits, and saves it in place; opened again, it asks for its password, refuses a wrong one, and
// the status bar's security item says how it is protected. File ▸ Remove protection… on a file
// opened with its open password asks for the permissions password, says when it doesn't match and
// changes nothing, then removes the protection, which a save writes. A signed file's Protect says
// how many signatures go and offers Save a protected copy…; a PDF/A file's says its claim goes. The
// passwords are the fixtures' own; neither is in a saved file.
import { copyFileSync, mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { closeAll, fixture, focusWindow, menuClick, open, openAndWait, waitForSharpSince, withText } from "../app.ts";
import { workingCopies } from "../paths.ts";

/** The fixtures' passwords, read from their sidecars: no password is written in a test. */
const WRITTEN = JSON.parse(readFileSync(fixture("fixtures", "encrypted", "written", "expected.json"), "utf8")) as {
  owner_password: string;
  files: Record<string, { password: string }>;
};
const OPEN = WRITTEN.files["r6-user.pdf"]?.password ?? "";
const OWNER = WRITTEN.owner_password;

const dir = join(workingCopies, "protect");

/** The dialog named `title`, once shown. */
async function dialogNamed(title: string): Promise<ReturnType<typeof $>> {
  const dialog = $('[role="dialog"]');
  await dialog.waitForDisplayed({ timeout: 20_000, timeoutMsg: `the ${title} dialog didn't open` });
  await browser.waitUntil(async () => (await dialog.getText()).includes(title), {
    timeoutMsg: `the dialog shown isn't ${title}`,
  });
  return dialog;
}

/** The field labelled `label` in `dialog`. */
async function field(dialog: ReturnType<typeof $>, label: string): Promise<ReturnType<typeof $>> {
  const id = await dialog.$(`label=${label}`).getAttribute("for");
  return dialog.$(`[id="${id}"]`);
}

/**
 * Chooses `value` in `select`. The desktop's WebDriver clicks with `el.click()`, which doesn't
 * choose an `<option>`: the value is set and `change` sent, as choosing one does.
 */
async function choose(select: ReturnType<typeof $>, value: string): Promise<void> {
  await browser.execute(
    (el, v) => {
      const target = el as unknown as HTMLSelectElement;
      target.value = v;
      target.dispatchEvent(new Event("change", { bubbles: true }));
    },
    await select,
    value,
  );
  await browser.waitUntil(async () => (await select.getValue()) === value, {
    timeoutMsg: `the Printing select didn't take "${value}"`,
  });
}

/**
 * Ticks or unticks the checkbox whose words are `name`. Its input is visually hidden inside its
 * label, and the desktop's WebDriver clicks with `el.click()` on whatever it found: the input is
 * clicked as a person's click on the words would, and the change awaited.
 */
async function toggle(name: string): Promise<void> {
  const flip = (words: string, read: boolean) =>
    browser.execute(
      (text, only) => {
        const label = [...globalThis.document.querySelectorAll('[role="dialog"] label')].find((l) =>
          (l.textContent ?? "").includes(text),
        );
        const input = label?.querySelector<HTMLInputElement>('input[type="checkbox"]');
        if (input == null) return undefined;
        if (!only) input.click();
        return input.checked;
      },
      words,
      read,
    );
  const before = await flip(name, true);
  if (before === undefined) throw new Error(`no checkbox "${name}"`);
  await flip(name, false);
  await browser.waitUntil(async () => (await flip(name, true)) === !before, {
    timeoutMsg: `"${name}" didn't change`,
  });
}

/** Waits until `text` shows; else fails with `what` and what the dialog says instead. */
async function saying(dialog: ReturnType<typeof $>, text: string, what: string): Promise<void> {
  try {
    await withText(text).waitForDisplayed({ timeout: 20_000 });
  } catch {
    const said = await dialog.getText().catch(() => "(no dialog)");
    throw new Error(`${what}; the dialog says: ${said}`);
  }
}

/** Waits until the shown document has nothing to save. */
async function saved(what: string): Promise<void> {
  await browser.waitUntil(async () => (await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)) === 0, {
    timeout: 20_000,
    timeoutMsg: what,
  });
}

/** The file at `path` holds neither fixture password. */
function noPasswordIn(path: string): void {
  const text = readFileSync(path).toString("latin1");
  expect(text.includes(OPEN) || text.includes(OWNER)).toBe(false);
}

/** Protects the shown file with both passwords, low-resolution printing and no copying, and saves it. */
async function protectWithLimits(): Promise<void> {
  await focusWindow();
  await menuClick("cmd:security.protect");
  const dialog = await dialogNamed("Protect document");
  await (await field(dialog, "Open password")).setValue(OPEN);
  await (await field(dialog, "Type it again")).setValue(OPEN);
  await toggle("Limit printing, copying and editing");
  await (await field(dialog, "Permissions password (needed to change these limits)")).setValue(OWNER);
  await choose(await field(dialog, "Printing"), "lowResolution");
  await toggle("Copy text and images");
  expect(await dialog.getText()).toContain("Screen readers can always read the text.");
  expect(await $("body").getHTML()).not.toContain(OWNER);
  await dialog.$("button=Protect and save").click();
  await dialog.waitForDisplayed({ reverse: true, timeout: 30_000, timeoutMsg: "Protect document didn't close" });
  await saved("the protected file wasn't saved");
}

/** Opens `path` again: a wrong password is refused, the open password opens it, and the panel says how it is protected. */
async function reopenAndRead(path: string): Promise<void> {
  const since = await open(path);
  const password = $('input[aria-label="Password"]');
  await password.setValue("not-the-password");
  await $("button=Open").click();
  await withText("Passwords are case-sensitive").waitForDisplayed({ timeoutMsg: "a wrong password wasn't refused" });
  await password.setValue(OPEN);
  await $("button=Open").click();
  await waitForSharpSince(0, since);
  const item = $("button*=Protected · AES-256");
  await item.waitForDisplayed({ timeout: 20_000, timeoutMsg: "the status bar has no security item" });
  expect(await item.getText()).toContain("opened with the open password");
  await item.click();
  const panel = $("aside*=Protection");
  await panel.waitForDisplayed({ timeoutMsg: "the protection panel didn't dock" });
  const facts = await panel.getText();
  expect(facts).toContain("Printing low resolution only");
  expect(facts).toContain("no copying");
}

describe("protect", () => {
  before(() => {
    mkdirSync(dir, { recursive: true });
  });

  beforeEach(async () => {
    await closeAll();
  });

  it("[cap G.01 desktop round-trip] [cap G.02 desktop round-trip] [cap G.03 desktop round-trip] [cap G.04 desktop round-trip] [cap G.11 desktop read] protects a file with both passwords and limits, saves it, and opens it again only with its password", async () => {
    const path = join(dir, "protected.pdf");
    copyFileSync(fixture("fixtures", "encrypted", "source.pdf"), path);
    await openAndWait(path);
    await protectWithLimits();
    const bytes = readFileSync(path).toString("latin1");
    expect(bytes).toContain("/Encrypt");
    noPasswordIn(path);
    await closeAll();
    await reopenAndRead(path);
  });

  it("[cap G.05 desktop round-trip] removes the protection after the permissions password, and a wrong one changes nothing", async () => {
    const path = join(dir, "remove.pdf");
    copyFileSync(fixture("fixtures", "encrypted", "written", "r6-user.pdf"), path);
    const since = await open(path);
    await $('input[aria-label="Password"]').setValue(OPEN);
    await $("button=Open").click();
    await waitForSharpSince(0, since);
    await focusWindow();
    await menuClick("cmd:security.remove-protection");
    const dialog = await dialogNamed("Remove protection");
    const owner = await field(dialog, "Permissions password");
    await owner.setValue(OPEN);
    await dialog.$("button=Remove protection").click();
    await saying(dialog, "That password doesn’t match", "a wrong permissions password wasn't refused");
    expect(await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)).toBe(0);
    await owner.setValue(OWNER);
    await dialog.$("button=Remove protection").click();
    await dialog.waitForDisplayed({ reverse: true, timeout: 20_000, timeoutMsg: "Remove protection didn't close" });
    await focusWindow();
    await menuClick("cmd:file.save");
    await saved("the file without its protection wasn't saved");
    expect(readFileSync(path).toString("latin1")).not.toContain("/Encrypt");
    await closeAll();
    await openAndWait(path);
    expect(await $('input[aria-label="Password"]').isDisplayed()).toBe(false);
  });
});

describe("protect's notices", () => {
  beforeEach(async () => {
    await closeAll();
  });

  it("says a signed file's protect removes its signature, and offers Save a protected copy…", async () => {
    await openAndWait(fixture("fixtures", "signed", "approval.pdf"));
    await focusWindow();
    await menuClick("cmd:security.protect");
    const dialog = await dialogNamed("Protect document");
    await withText("Protecting removes 1 signature.").waitForDisplayed({
      timeout: 20_000,
      timeoutMsg: "the signed-file notice didn't show",
    });
    expect(await dialog.$("button=Save a protected copy…").isDisplayed()).toBe(true);
    expect(await dialog.$("button=Remove signature and protect").isDisplayed()).toBe(true);
    await dialog.$("button=Cancel").click();
    await dialog.waitForDisplayed({ reverse: true, timeoutMsg: "Protect document didn't close" });
    expect(await browser.execute(() => globalThis.__laminaE2e?.unsaved() ?? 0)).toBe(0);
  });

  it("says a PDF/A file's claim goes before it is protected", async () => {
    await openAndWait(fixture("fixtures", "forms", "pdfa-form.pdf"));
    await focusWindow();
    await menuClick("cmd:security.protect");
    const dialog = await dialogNamed("Protect document");
    await withText("This file says it meets PDF/A.").waitForDisplayed({
      timeout: 20_000,
      timeoutMsg: "the PDF/A notice didn't show",
    });
    expect(await dialog.$("button=Remove the PDF/A claim and protect").isDisplayed()).toBe(true);
    await dialog.$("button=Cancel").click();
    await dialog.waitForDisplayed({ reverse: true, timeoutMsg: "Protect document didn't close" });
  });
});
