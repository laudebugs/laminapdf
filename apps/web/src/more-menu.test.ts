import { isMenuEntry, MENU_SEPARATOR, type MenuEntry, type MenuNode } from "@laminapdf/ui";
import { describe, expect, it } from "vitest";
import { arrangeMore } from "./more-menu.ts";

/** An item named after its id. */
const item = (id: string): MenuEntry<string> => ({ id, label: id, icon: "file" });

/** The menu as text: items by id, "—" for a separator, a submenu as `name ▸ [its items]`. */
function shape(nodes: readonly MenuNode<string>[]): unknown[] {
  return nodes.map((node) => {
    if (isMenuEntry(node)) return node.id;
    return node.kind === "separator" ? "—" : { [`${node.id} ▸`]: shape(node.items) };
  });
}

const EVERY_ITEM = [
  "undo",
  "redo",
  "history",
  "initial-view",
  "sanitise",
  "redact",
  "protect",
  "rotate-right",
  "rotate-left",
  "link",
  "redact-phone",
  "form-design-phone",
  "save-copy",
  "export",
  "print",
  "properties",
  "inspect",
  "install",
  "open",
  "close",
  "rotate",
  "settings",
  "shortcuts",
  "capabilities",
  "privacy",
].map(item);

describe("the More menu's arrangement", () => {
  it("puts the rarer items in Pages, Protect, More file actions and Help, and leaves Undo and Redo to the top bar", () => {
    expect(shape(arrangeMore(EVERY_ITEM, false))).toEqual([
      "rotate",
      "initial-view",
      "—",
      "history",
      "link",
      "form-design-phone",
      "—",
      { "more.pages ▸": ["rotate-right", "rotate-left"] },
      { "more.protect ▸": ["sanitise", "redact", "redact-phone", "protect", "inspect"] },
      "—",
      "save-copy",
      "export",
      "print",
      { "more.file ▸": ["properties", "open", "install"] },
      "—",
      "close",
      "—",
      "settings",
      { "more.help ▸": ["shortcuts", "capabilities", "privacy"] },
    ]);
  });

  it("starts a phone's sheet with Redo, as its top bar has Undo alone", () => {
    const sheet = shape(arrangeMore(EVERY_ITEM, true));
    expect(sheet.slice(0, 3)).toEqual(["redo", "—", "rotate"]);
    expect(sheet).not.toContain("undo");
  });

  it("keeps an item the layout doesn't place, in a last group of its own", () => {
    const nodes = arrangeMore([item("print"), item("something-new")], false);
    expect(shape(nodes).slice(-2)).toEqual(["—", "something-new"]);
  });

  it("skips what isn't offered now, Install among them until the channels launch", () => {
    const nodes = arrangeMore([item("properties"), item("open"), item("close")], false);
    const file = nodes.find((node) => "kind" in node && node.kind === "submenu");
    expect(file === undefined ? [] : shape([file])).toEqual([{ "more.file ▸": ["properties", "open"] }]);
    expect(nodes).toContain(MENU_SEPARATOR);
  });
});
