// A command as a menu item, for menus whose items run commands: the zoom menu, the top bar's own
// items in More.

import type { MenuEntry } from "../overlays/popover.js";
import type { CommandView } from "./react.js";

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
    ...(command.icon === undefined ? {} : { icon: command.icon }),
    ...(command.shortcut === undefined ? {} : { shortcut: command.shortcut }),
    ...(availability.state === "disabled" ? { isDisabled: true, disabledReason: availability.reason } : {}),
    ...extra,
  };
}
