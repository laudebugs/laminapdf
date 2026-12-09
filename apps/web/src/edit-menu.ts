// The More menu's edit items (the web's Edit menu, O01), made from the registered edit commands,
// and the Link tool, which left the top bar so the bar fits one row. They load with the commands,
// once a document is open (later.ts, #380): before that there are none.

import type { CommandContext, CommandId, CommandRegistry, EditControls, GatedEntry } from "@laminapdf/ui";
import { chipKeys } from "@laminapdf/ui";
import { laterMessage, toolsOf } from "@laminapdf/ui/editing";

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

/** An edit item of the More menu: a command's, or the Link tool's. */
export type EditMenuId = keyof typeof EDIT_MENU | "link";

/**
 * The More menu's edit items: Link first, then the registered commands' (ADR 0024 §3), each with
 * its title, shortcut and whether it can run now. Plain data only: `useEditMenu` keeps them as JSON.
 */
export function editMenuItems(registry: CommandRegistry, context: CommandContext): GatedEntry<EditMenuId>[] {
  const commandItems = (Object.entries(EDIT_MENU) as [keyof typeof EDIT_MENU, CommandId][]).flatMap(
    ([id, commandId]) => {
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
    },
  );
  const link = context.edits === undefined ? undefined : linkItem(context.edits);
  // Link first, after the bar's own View settings and Reader mode (design language §7.1).
  return link === undefined ? commandItems : [link, ...commandItems];
}

/** Runs the edit item `id`: the Link tool on or off, or its command through the registry, so one that can't run now doesn't. */
export function runEditMenuItem(registry: CommandRegistry, context: CommandContext, id: EditMenuId): void {
  if (id === "link") {
    if (context.edits !== undefined) toggleLinkTool(context.edits);
    return;
  }
  // A failure is the session's to say.
  void registry.run(EDIT_MENU[id], context).catch(() => undefined);
}

/**
 * Calls `listener` when the Link item changes, as the tool on changes; the commands' own changes
 * reach the menu through the registry. Returns the unsubscribe.
 */
export function subscribeEditMenuTools(context: CommandContext, listener: () => void): () => void {
  return context.edits === undefined ? () => undefined : toolsOf(context.edits).subscribe(listener);
}

/** The Link tool's item, once the session's tools have it: "Link", or "Stop adding links" while it is on. */
function linkItem(edits: EditControls): GatedEntry<EditMenuId> | undefined {
  const state = toolsOf(edits).getState();
  if (!state.tools.has("link")) return undefined;
  const on = state.current === "link";
  return { id: "link", label: laterMessage(on ? "link.tool.stop" : "link.tool"), icon: "link" };
}

/** Turns the Link tool on, or off again, back to selecting text. */
function toggleLinkTool(edits: EditControls): void {
  const tools = toolsOf(edits);
  tools.use(tools.getState().current === "link" ? "select" : "link");
}
