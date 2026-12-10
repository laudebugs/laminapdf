// The bookmarks and attachments panels on a file whose permissions forbid their edits: the controls
// stay, disabled, under the reason, as Edit mode's inspector does.
import { afterEach, describe, expect, it } from "vitest";
import { type AttachmentData, AttachmentsPanel } from "../../src/dialogs.ts";
import { BookmarkEditor, bookmarkWords, forbiddenReason } from "../../src/editing.ts";
import { cleanup, renderIn } from "./render.tsx";

afterEach(cleanup);

const FILE: AttachmentData = {
  id: "e12.0",
  name: "factur-x.xml",
  description: "Invoice data",
  mime: "text/xml",
  size: 18_432,
  hasChecksum: false,
  relationship: "data",
  embedded: true,
  holders: [{ kind: "embeddedFiles" }],
};

const FILE_ACTIONS = {
  onSelect: () => undefined,
  pageName: (index: number) => String(index + 1),
  saveLabel: "Download",
  onSave: () => undefined,
  onAdd: () => undefined,
  onDrop: () => undefined,
  onChange: () => undefined,
  onDelete: () => undefined,
};

const BOOKMARK_ACTIONS = {
  apple: false,
  onNavigate: () => undefined,
  onAdd: () => undefined,
  onRename: () => undefined,
  onMove: () => undefined,
  onDelete: () => undefined,
  onStyle: () => undefined,
  onShowChildren: () => undefined,
  onUseCurrentView: () => undefined,
  onNamedDestinations: () => undefined,
};

/** Whether each control named in `names` is disabled, by its accessible name, a part of it, or its visible text. */
function disabled(names: readonly string[]): Record<string, boolean | undefined> {
  const controls = [...document.querySelectorAll<HTMLButtonElement | HTMLTextAreaElement>("button, textarea")];
  const named = (name: string) =>
    controls.find(
      (c) =>
        c.getAttribute("aria-label") === name ||
        c.textContent?.trim() === name ||
        // A select's button: named by its value and then its label.
        (c.getAttribute("aria-labelledby") ?? "")
          .split(" ")
          .some((id) => document.getElementById(id)?.textContent === name) ||
        (c.id !== "" && document.querySelector(`label[for="${c.id}"]`)?.textContent === name),
    );
  return Object.fromEntries(names.map((name) => [name, named(name)?.disabled]));
}

const ATTACHMENT_CONTROLS = ["Add file…", "Delete attachment", "Description", "Relationship"];

describe("the attachments panel in Organise", () => {
  it("disables adding, describing and deleting a file under the reason when the file's limits forbid it", () => {
    const reason = forbiddenReason(["edit"], "edit");
    renderIn(<AttachmentsPanel files={[FILE]} organise selected={FILE.id} locked={reason} {...FILE_ACTIONS} />);
    expect({
      controls: disabled(ATTACHMENT_CONTROLS),
      reason: document.querySelector(".paper-notice")?.textContent?.trim(),
      drop: document.querySelector(".paper-attachments-drop") === null,
    }).toEqual({
      controls: Object.fromEntries(ATTACHMENT_CONTROLS.map((name) => [name, true])),
      reason,
      drop: true,
    });
  });

  it("leaves them enabled when nothing is forbidden", () => {
    renderIn(<AttachmentsPanel files={[FILE]} organise selected={FILE.id} {...FILE_ACTIONS} />);
    expect(disabled(ATTACHMENT_CONTROLS)).toEqual(Object.fromEntries(ATTACHMENT_CONTROLS.map((name) => [name, false])));
  });
});

describe("the bookmark editor", () => {
  const items = [{ id: "o5.0", title: "Summary", at: { page: 0, y: 0 }, children: [] }];

  it("is read-only under the reason when the file's limits forbid changing its bookmarks", () => {
    const reason = bookmarkWords("bookmarks.forbidden");
    renderIn(<BookmarkEditor items={items} locked={reason} {...BOOKMARK_ACTIONS} />);
    expect({
      add: disabled(["Add bookmark"])["Add bookmark"],
      reason: document.querySelector(".paper-notice")?.textContent?.trim(),
      grips: document.querySelectorAll(".paper-outline-grip").length,
    }).toEqual({ add: true, reason, grips: 0 });
  });

  it("can be changed when nothing is forbidden", () => {
    renderIn(<BookmarkEditor items={items} {...BOOKMARK_ACTIONS} />);
    expect({
      add: disabled(["Add bookmark"])["Add bookmark"],
      grips: document.querySelectorAll(".paper-outline-grip").length,
    }).toEqual({ add: false, grips: 1 });
  });
});
