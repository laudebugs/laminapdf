// The More menu's edit items (the web's Edit menu, O01), made from the registered edit commands.
// They load with the commands, once a document is open (later.ts, #380): before that there are none.

import type { CommandContext, CommandId, CommandRegistry, GatedEntry } from "@laminapdf/ui";
import { chipKeys } from "@laminapdf/ui";

/** The More menu's edit items (the web's Edit menu, O01), and the command each runs. */
const EDIT_MENU = {
  undo: "edit.undo",
  redo: "edit.redo",
  history: "edit.history",
  "initial-view": "organise.initial-view",
  sanitise: "security.sanitise",
  redact: "redact.open",
  // A phone's More says Redact isn't offered there (G08); only one of the two is ever shown.
  "redact-phone": "redact.on-larger-screen",
  // A phone's More says Form design isn't offered there (P05), as for Redact.
  "form-design-phone": "form-design.on-larger-screen",
  protect: "security.protect",
  "rotate-right": "pages.rotate-right",
  "rotate-left": "pages.rotate-left",
} as const satisfies Record<string, CommandId>;

/** An edit item of the More menu. */
export type EditMenuId = keyof typeof EDIT_MENU;

/**
 * The More menu's edit items, from their registered commands (ADR 0024 §3): the title, the
 * shortcut and whether each can run now. Plain data only: `useEditMenu` keeps them as JSON.
 */
export function editMenuItems(registry: CommandRegistry, context: CommandContext): GatedEntry<EditMenuId>[] {
  return (Object.entries(EDIT_MENU) as [EditMenuId, CommandId][]).flatMap(([id, commandId]) => {
    const command = registry.get(commandId);
    const availability = registry.availability(commandId, context);
    if (command === undefined || availability.state === "hidden") return [];
    const shortcut = chipKeys(command, context);
    return [
      {
        id,
        label: registry.title(command, context),
        ...(command.icon === undefined ? {} : { icon: command.icon }),
        ...(shortcut === undefined ? {} : { shortcut }),
        ...(availability.state === "disabled" ? { isDisabled: true, disabledReason: availability.reason } : {}),
      },
    ];
  });
}

/** Runs the edit item `id`'s command through the registry, so one that can't run now doesn't. */
export function runEditMenuItem(registry: CommandRegistry, context: CommandContext, id: EditMenuId): void {
  // A failure is the session's to say.
  void registry.run(EDIT_MENU[id], context).catch(() => undefined);
}
