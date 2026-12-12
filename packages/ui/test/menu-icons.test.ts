// Every menu item shows an icon before its label (design language §7.26). A `MenuEntry` requires
// one, so a menu written out item by item can't leave it out; a command's menu item takes the
// command's icon, so this checks every command that one of lamina's own menus can show. Organise's
// and the Comments panel's commands take theirs from maps the type checker holds complete.

import { describe, expect, it } from "vitest";
import { desktopCommands } from "../src/commands/desktop-commands.ts";
import { editCommands } from "../src/commands/edit-commands.ts";
import { readerCommands } from "../src/commands/reader-commands.ts";
import type { AnyCommand, CommandHome } from "../src/commands/types.ts";

/** The homes that are menus lamina draws: the OS draws the native menus, which have no icons. */
const MENU_HOMES: readonly CommandHome[] = [
  "file-menu",
  "edit-menu",
  "view-menu",
  "help-menu",
  "zoom-control",
  "organise-toolbar",
  "comments-panel",
];

const inAMenu = (command: AnyCommand) => (command.home ?? []).some((home) => MENU_HOMES.includes(home));
const withoutIcon = (commands: readonly AnyCommand[]) =>
  commands.filter((command) => command.icon === undefined).map((command) => command.id);

describe("menu icons", () => {
  it("gives an icon to every reader and desktop command that a lamina menu shows", () => {
    expect(withoutIcon([...readerCommands(), ...desktopCommands()].filter(inAMenu))).toEqual([]);
  });

  it("gives every edit command an icon: each shows in the More menu, the Save menu or the history", () => {
    expect(withoutIcon(editCommands())).toEqual([]);
  });

  it("gives the Save menu's three options an icon", () => {
    const commands = new Map([...readerCommands(), ...editCommands()].map((command) => [command.id, command]));
    for (const id of ["file.save-as", "file.save-optimised", "file.save-copy"] as const) {
      expect(commands.get(id)?.icon, id).toBeDefined();
    }
  });
});
