// The home screen's Recent list: Clear list has a home whatever the list holds, beside Continue
// reading when that is the only document, else in the Recent section's heading. An entry whose file
// is gone can't be opened, only removed. A document opened from a web address names its site.

import { afterEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import { RecentList } from "../../src/index.ts";
import { cleanup, renderIn } from "./render.tsx";

afterEach(() => cleanup());

const REPORT = { id: "a", name: "report.pdf", size: 1000, lastOpened: 0, pages: 24 };
const NOTES = { id: "b", name: "notes.pdf", size: 500, lastOpened: 0, pages: 3 };

describe("Clear list", () => {
  it("sits beside Continue reading when that is the only document, and clears", async () => {
    let cleared = 0;
    renderIn(
      <RecentList
        entries={[REPORT]}
        continueReading={{ entry: REPORT, page: 11, pageCount: 24 }}
        onOpen={() => {}}
        onClear={() => cleared++}
      />,
    );
    await page.getByRole("heading", { name: "Continue reading" }).element();
    expect(page.getByRole("heading", { name: "Recent" }).query()).toBeNull();
    await page.getByRole("button", { name: "Clear list" }).click();
    expect(cleared).toBe(1);
  });

  it("appears once, in the Recent section, when other documents are listed", async () => {
    renderIn(
      <RecentList
        entries={[REPORT, NOTES]}
        continueReading={{ entry: REPORT, page: 11, pageCount: 24 }}
        onOpen={() => {}}
        onClear={() => {}}
      />,
    );
    await page.getByRole("heading", { name: "Recent" }).element();
    expect(page.getByRole("button", { name: "Clear list" }).elements()).toHaveLength(1);
  });
});

describe("an entry whose file is gone", () => {
  const GONE = { ...NOTES, missing: true, hasHandle: false };

  it("says the file wasn't found and isn't a button", async () => {
    renderIn(<RecentList entries={[REPORT, GONE]} onOpen={() => {}} onClear={() => {}} onRemove={() => {}} />);
    await page.getByText("This device · File not found").element();
    expect(page.getByRole("button", { name: /^notes\.pdf/ }).query()).toBeNull();
  });

  it("removes that entry when its Remove is pressed", async () => {
    const removed: string[] = [];
    renderIn(
      <RecentList
        entries={[REPORT, GONE]}
        onOpen={() => {}}
        onClear={() => {}}
        onRemove={(entry) => removed.push(entry.id)}
      />,
    );
    await page.getByRole("button", { name: "Remove notes.pdf from recent files" }).click();
    expect(removed).toEqual(["b"]);
  });

  it("offers no Remove when the app can't remove one entry", async () => {
    renderIn(<RecentList entries={[GONE]} onOpen={() => {}} onClear={() => {}} />);
    await page.getByText("This device · File not found").element();
    expect(page.getByRole("button", { name: /^Remove/ }).query()).toBeNull();
  });
});

describe("an entry the app can't reopen on its own", () => {
  const CHOOSE = { ...NOTES, hasHandle: false, missing: false };

  it("stays a button that says the file must be chosen again", async () => {
    const opened: string[] = [];
    renderIn(<RecentList entries={[REPORT, CHOOSE]} onOpen={(entry) => opened.push(entry.id)} onClear={() => {}} />);
    await page.getByText("This device · 3 pages · Choose the file again to reopen").element();
    await page.getByRole("button", { name: /^notes\.pdf/ }).click();
    expect(opened).toEqual(["b"]);
  });

  it("says so on its row only", async () => {
    renderIn(<RecentList entries={[{ ...REPORT, hasHandle: true }, CHOOSE]} onOpen={() => {}} onClear={() => {}} />);
    await page.getByText(/Choose the file again/).element();
    expect(page.getByText(/Choose the file again/).elements()).toHaveLength(1);
  });

  it("can be removed, without removing the others", async () => {
    const removed: string[] = [];
    renderIn(
      <RecentList
        entries={[{ ...REPORT, hasHandle: true }, CHOOSE]}
        onOpen={() => {}}
        onClear={() => {}}
        onRemove={(entry) => removed.push(entry.id)}
      />,
    );
    await page.getByRole("button", { name: "Remove notes.pdf from recent files" }).click();
    expect([removed, page.getByRole("button", { name: /^Remove/ }).elements().length]).toEqual([["b"], 1]);
  });

  it("is still opened by pressing its name", async () => {
    const opened: string[] = [];
    renderIn(
      <RecentList
        entries={[CHOOSE]}
        onOpen={(entry) => opened.push(entry.id)}
        onClear={() => {}}
        onRemove={() => {}}
      />,
    );
    await page.getByRole("button", { name: /^notes\.pdf/ }).click();
    expect(opened).toEqual(["b"]);
  });
});

describe("the row a document opens from and closes into", () => {
  it("is marked for the view switch, under Continue reading as in the list, and no other row is", async () => {
    const marked = () =>
      [...document.querySelectorAll(".paper-recent-row[data-document-origin]")].map((row) => row.textContent);
    renderIn(
      <RecentList
        entries={[REPORT, NOTES]}
        continueReading={{ entry: REPORT, page: 11, pageCount: 24 }}
        onOpen={() => {}}
        onClear={() => {}}
        originId={NOTES.id}
      />,
    );
    await page.getByRole("heading", { name: "Recent" }).element();
    expect(marked()).toEqual([expect.stringContaining("notes.pdf")]);
    cleanup();
    renderIn(
      <RecentList
        entries={[REPORT, NOTES]}
        continueReading={{ entry: REPORT, page: 11, pageCount: 24 }}
        onOpen={() => {}}
        onClear={() => {}}
        originId={REPORT.id}
      />,
    );
    await page.getByRole("heading", { name: "Continue reading" }).element();
    expect(marked()).toEqual([expect.stringContaining("report.pdf")]);
  });
});

describe("an entry opened from a web address", () => {
  const LINK = {
    id: "c",
    name: "q3.pdf",
    size: 0,
    lastOpened: 0,
    pages: 36,
    hasHandle: false,
    url: "https://files.example.org/reports/q3.pdf?token=abc",
  };

  it("names its site in place of this device, with a link icon, and never asks for the file", async () => {
    const opened: string[] = [];
    renderIn(
      <RecentList
        entries={[{ ...REPORT, hasHandle: true }, LINK]}
        onOpen={(entry) => opened.push(entry.id)}
        onClear={() => {}}
        onRemove={() => {}}
      />,
    );
    const meta = page.getByText("files.example.org · 36 pages");
    await expect.element(meta).toBeVisible();
    expect(meta.element().querySelector("svg")).not.toBeNull();
    expect(page.getByText(/Choose the file again/).query()).toBeNull();
    expect(page.getByRole("button", { name: "Remove q3.pdf from recent files" }).query()).toBeNull();
    await page.getByText("q3.pdf").click();
    expect(opened).toEqual(["c"]);
  });

  it("says its site under Continue reading too", async () => {
    renderIn(
      <RecentList
        entries={[LINK]}
        continueReading={{ entry: LINK, page: 4, pageCount: 36 }}
        onOpen={() => {}}
        onClear={() => {}}
      />,
    );
    await expect.element(page.getByText("files.example.org · page 5 of 36")).toBeVisible();
  });
});
