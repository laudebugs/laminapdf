// The More menu's shape: a short top level in groups, so it fits a short window, with the rarer
// items a level down in Pages ▸, Protect ▸, More file actions ▸ and Help ▸. The top bar puts View
// settings and Reader mode before it, in its first group. Undo and Redo are on the top bar, so
// they leave the menu; a phone's bar has Undo alone, so its sheet starts with Redo.

import { MENU_SEPARATOR, type MenuEntry, type MenuNode, message, tidyMenu } from "@laminapdf/ui";

/** An icon's name, as menu items take it. */
type IconName = NonNullable<MenuEntry<string>["icon"]>;

/** A submenu's place in the layout: its key, name and icon, and the items it holds, by id. */
interface SubmenuPlace {
  readonly kind: "submenu";
  readonly id: string;
  readonly label: string;
  readonly icon: IconName;
  readonly ids: readonly string[];
}

/** One place in the layout: an item by its id, a separator, or a submenu. */
type Place = string | typeof MENU_SEPARATOR | SubmenuPlace;

/** The submenu named by the message `name`, which is also its key, holding `ids`. */
function submenu(
  name: "more.pages" | "more.protect" | "more.file" | "more.help",
  icon: IconName,
  ids: readonly string[],
): SubmenuPlace {
  return { kind: "submenu", id: name, label: message(name), icon, ids };
}

/**
 * Where each of the More menu's items goes; an item that isn't offered now is skipped. A function,
 * not a constant, so the submenus' names are read when the menu is made.
 */
function moreLayout(): readonly Place[] {
  return [
    // The view group, after the bar's View settings and Reader mode.
    "rotate",
    "initial-view",
    MENU_SEPARATOR,
    "history",
    "link",
    "form-design-phone",
    MENU_SEPARATOR,
    submenu("more.pages", "single-page", ["rotate-right", "rotate-left"]),
    submenu("more.protect", "network-shield", ["sanitise", "redact", "redact-phone", "protect", "inspect"]),
    MENU_SEPARATOR,
    "save-copy",
    "export",
    "print",
    // Install Lamina PDF… is here only once the channels have launched (launch.ts).
    submenu("more.file", "file", ["properties", "open", "install"]),
    MENU_SEPARATOR,
    "close",
    MENU_SEPARATOR,
    "settings",
    submenu("more.help", "help", ["shortcuts", "capabilities", "privacy"]),
  ];
}

/**
 * Items the top bar has, which the menu leaves out: they count as placed from the start, so they
 * never fall into the last group either.
 */
const ON_THE_TOP_BAR = ["undo", "redo"] as const;

/** What a phone's More sheet starts with: its top bar has Undo, while there is a step, but no Redo. */
const PHONE_FIRST = ["redo"] as const;

/**
 * `entries` in the More menu's groups and submenus, without Undo and Redo, except a phone's Redo,
 * which comes first. An entry the layout doesn't place goes in a last group of its own, so no item is
 * ever lost from the menu. Submenus with nothing in them, and the separators they leave, are dropped.
 */
export function arrangeMore<Id extends string>(entries: readonly MenuEntry<Id>[], phone: boolean): MenuNode<Id>[] {
  const byId = new Map<string, MenuEntry<Id>>(entries.map((entry) => [entry.id, entry]));
  const layout: readonly Place[] = phone ? [...PHONE_FIRST, MENU_SEPARATOR, ...moreLayout()] : moreLayout();
  const placed = new Set<string>(ON_THE_TOP_BAR);
  // The entry `id`, if it is offered now, marked as placed either way.
  const take = (id: string): MenuEntry<Id>[] => {
    placed.add(id);
    const entry = byId.get(id);
    return entry === undefined ? [] : [entry];
  };
  const nodes = layout.flatMap((place): MenuNode<Id>[] => {
    if (typeof place === "string") return take(place);
    if (place.kind === "separator") return [MENU_SEPARATOR];
    const items = place.ids.flatMap(take);
    return [{ kind: "submenu", id: place.id, label: place.label, icon: place.icon, items }];
  });
  const unplaced = entries.filter((entry) => !placed.has(entry.id));
  return tidyMenu([...nodes, MENU_SEPARATOR, ...unplaced]);
}
