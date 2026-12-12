// Every menu item shows an icon before its label (design language §7.26). Organise's and the
// Comments panel's commands take theirs from maps the type checker holds complete; these are the
// menus whose commands are listed one by one.

import { describe, expect, it } from "vitest";
import { editCommands } from "../src/commands/edit-commands.ts";
import { readerCommands } from "../src/commands/reader-commands.ts";

describe("menu icons", () => {
  it("gives every edit command an icon: each shows in the More menu, the Save menu or the history", () => {
    const missing = editCommands()
      .filter((command) => command.icon === undefined)
      .map((command) => command.id);
    expect(missing).toEqual([]);
  });

  it("gives the Save menu's three options an icon", () => {
    const commands = new Map([...readerCommands(), ...editCommands()].map((command) => [command.id, command]));
    for (const id of ["file.save-as", "file.save-optimised", "file.save-copy"] as const)
      expect(commands.get(id)?.icon, id).toBeDefined();
  });
});
