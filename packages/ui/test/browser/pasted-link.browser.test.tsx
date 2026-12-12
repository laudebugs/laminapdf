// A link pasted on the home screen (design language §7.20): the drop zone asks once before the
// reader asks the site for the file, and leaves every other paste alone.

import axe from "axe-core";
import { afterEach, describe, expect, it } from "vitest";
import { page, userEvent } from "vitest/browser";
import { OpenDropZone, PlatformProvider, ReaderController } from "../../src/index.ts";
import { fakePlatform } from "../fakes.ts";
import { cleanup, focused, renderIn } from "./render.tsx";

afterEach(cleanup);

const LINK = "https://example.com/reports/q3.pdf";

/** The home screen, with the links the web reader takes unless `links` is false; `opened` collects the addresses it was told to open. */
function home({ links = true }: { links?: boolean } = {}) {
  const platform = fakePlatform({ flags: { canOpenUrl: links } });
  const reader = new ReaderController(platform, async () => ({ pageCount: 1 }));
  const opened: string[] = [];
  renderIn(
    <PlatformProvider platform={platform}>
      <OpenDropZone reader={reader} keys="other" onOpenLink={(url) => opened.push(url)}>
        <input aria-label="A field" />
      </OpenDropZone>
    </PlatformProvider>,
  );
  return { opened, reader };
}

/** Pastes `text` as a person would, into whatever has the focus; whether the page's own handling was stopped. */
function paste(text: string, target: EventTarget = document.body, extra?: File): boolean {
  const data = new DataTransfer();
  data.setData("text/plain", text);
  if (extra !== undefined) data.items.add(extra);
  // Firefox ignores the clipboard data a ClipboardEvent is made with, so it is put on a plain event.
  const event = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "clipboardData", { value: data });
  target.dispatchEvent(event);
  return event.defaultPrevented;
}

const idle = () => page.getByRole("button", { name: "Choose a file" });

describe("pasting a link on the home screen", () => {
  it("says it takes a link, where it takes one", async () => {
    home();
    await expect.element(page.getByText("or paste a PDF or a link with", { exact: false })).toBeVisible();
  });

  it("asks once, with where the file would come from, and asks the site for nothing yet", async () => {
    const { opened } = home();
    expect(paste(LINK)).toBe(true);
    await expect.element(page.getByText("Open q3.pdf from example.com?")).toBeVisible();
    await expect.element(page.getByText(LINK)).toBeVisible();
    expect(opened).toEqual([]);
  });

  it("opens it on Open, and on Enter, which Open has the focus for", async () => {
    const { opened } = home();
    paste(LINK);
    await expect.element(page.getByRole("button", { name: /^Open/ })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(opened).toEqual([LINK]);
    await expect.element(idle()).toBeVisible();
    paste(LINK);
    await page.getByRole("button", { name: /^Open/ }).click();
    expect(opened).toEqual([LINK, LINK]);
  });

  it("puts the zone back on Cancel, and on Escape wherever the focus is, with the focus on the heading", async () => {
    const { opened } = home();
    paste(LINK);
    await page.getByRole("button", { name: /^Cancel/ }).click();
    await expect.element(idle()).toBeVisible();
    expect(focused().tagName).toBe("H1");
    paste(LINK);
    await expect.element(page.getByText("Open q3.pdf from example.com?")).toBeVisible();
    await userEvent.keyboard("{Escape}");
    await expect.element(idle()).toBeVisible();
    expect(opened).toEqual([]);
  });

  it("asks about the page at a site when the address names no file", async () => {
    home();
    paste("https://www.example.com/");
    await expect.element(page.getByText("Open the page at www.example.com?")).toBeVisible();
  });

  it("refuses an http: link, and offers the same address over https:", async () => {
    const { opened } = home();
    paste("http://example.com/reports/q3.pdf");
    await expect.element(page.getByText("Lamina PDF opens only secure addresses.")).toBeVisible();
    await page.getByRole("button", { name: "Try https:// instead" }).click();
    await expect.element(page.getByText("Open q3.pdf from example.com?")).toBeVisible();
    await page.getByRole("button", { name: /^Open/ }).click();
    expect(opened).toEqual(["https://example.com/reports/q3.pdf"]);
  });

  it.each([
    ["ordinary text", "Q3 board report"],
    ["a sentence that holds a link", `see ${LINK} for the report`],
    ["two links", `${LINK} ${LINK}`],
    ["a script", "javascript:alert(1)"],
    ["a data address", "data:text/html,<script>alert(1)</script>"],
    ["a file address", "file:///etc/passwd"],
    ["nothing", "   "],
  ])("leaves %s to the page", async (_what, text) => {
    home();
    expect(paste(text)).toBe(false);
    await expect.element(idle()).toBeVisible();
  });

  it("leaves a link pasted into a text field to the field", async () => {
    home();
    const field = document.querySelector("input") as HTMLInputElement;
    field.focus();
    expect(paste(LINK, field)).toBe(false);
    await expect.element(idle()).toBeVisible();
  });

  it("takes the file when the clipboard holds a file and a link", async () => {
    const { reader } = home();
    const file = new File(["%PDF-1.7\n"], "a.pdf", { type: "application/pdf" });
    expect(paste(LINK, document.body, file)).toBe(true);
    await expect.poll(() => reader.getState().phase).not.toBe("empty");
    expect(document.body.textContent).not.toContain("example.com?");
  });

  it("ignores links where the shell can't open addresses, and keeps its old line", async () => {
    home({ links: false });
    await expect.element(page.getByText("or paste one with", { exact: false })).toBeVisible();
    expect(paste(LINK)).toBe(false);
    await expect.element(idle()).toBeVisible();
  });

  it("passes axe with the question showing, and with the https: offer", async () => {
    home();
    for (const link of [LINK, "http://example.com/a.pdf"]) {
      paste(link);
      await expect.element(page.getByRole("status")).toBeVisible();
      const { violations } = await axe.run(document.body, {
        runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] },
      });
      expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id)).toEqual([]);
      await userEvent.keyboard("{Escape}");
    }
  });
});
