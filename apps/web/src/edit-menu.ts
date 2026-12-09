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
 * The More menu's edit items, from their registered commands (ADR 0024 §3): the title, the
 * shortcut and whether each can run now; and how to run one.
 */
export function editMenu(
  registry: CommandRegistry,
  context: CommandContext,
  /**
   * The registry's version and the session's state. The items read both through `registry` and
   * `context.edits`, which stay the same objects while they change, so the React Compiler, which
   * memoises this call on its arguments, would keep stale items. Passing the values themselves is
   * the dependency it can see; the function needn't read them.
   */
  _changesWith: { readonly version: number; readonly state: unknown },
): { readonly items: GatedEntry<EditMenuId>[]; readonly run: (id: EditMenuId) => void } {
  const run = (id: EditMenuId) => {
    if (id === "link") {
      if (context.edits !== undefined) toggleLinkTool(context.edits);
      return;
    }
    // Through the registry, so a command that can't run now doesn't; a failure is the session's to say.
    registry.run(EDIT_MENU[id], context).catch(() => undefined);
  };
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
  return { items: link === undefined ? commandItems : [link, ...commandItems], run };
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
