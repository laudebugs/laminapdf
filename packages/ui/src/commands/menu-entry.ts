// A command as a menu item, for menus whose items run commands: the zoom menu, the top bar's own
// items in More.

import type { IconName } from "@laminapdf/icons";
import type { MenuEntry } from "../overlays/popover.js";
import type { CommandView } from "./react.js";

/**
 * A command's icon in a menu. Every command a lamina menu shows has its own (test/menu-icons.test.ts
 * checks them), so `action`, a generic mark, only stands in for one registered from elsewhere
 * without an icon: the item keeps an icon rather than a gap in its column.
 */
export function menuIcon(command: { readonly icon?: IconName | undefined }): IconName {
  return command.icon ?? "action";
}

/**
 * `command` as the menu entry `id`: its icon, title and shortcut chip, disabled with its reason
 * when it can't run; `extra` adds to or overrides any of those (another icon or label).
 */
export function commandEntry<Id extends string>(
  id: Id,
  command: CommandView,
  extra: Partial<MenuEntry<Id>> = {},
): MenuEntry<Id> {
  const { availability } = command;
  return {
    id,
    label: command.title,
    icon: menuIcon(command),
    ...(command.shortcut === undefined ? {} : { shortcut: command.shortcut }),
    ...(availability.state === "disabled" ? { isDisabled: true, disabledReason: availability.reason } : {}),
    ...extra,
  };
}
