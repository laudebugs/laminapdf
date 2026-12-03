// Redact mode's commands (Paper G08): Redact… on Edit's toolbar and in the palette, Mark for
// redaction on the selection's toolbar, the two marking tools, Preview result, Accept all, Next to
// review and Done. Each is delegated: the app gives each a handler once a document is open, and
// each switches to Redact first, so the palette's Mark text works in any mode. None has a single-key
// shortcut: redaction is deliberate. A phone gets no handlers for them, and instead Redact on a
// larger screen, which says why it can't run.

import type { IconName } from "@laminapdf/icons";
import { delegatedCommand } from "../commands/delegated.js";
import type { CommandRegistry } from "../commands/registry.js";
import type { Command, CommandHome, CommandId } from "../commands/types.js";
import { laterMessage } from "../later-messages.js";

/** Redact mode's tools: Select (neither marking tool on), Mark text and Mark area. */
export const REDACT_TOOLS = ["select", "text", "area"] as const;

/** One of them. */
export type RedactTool = (typeof REDACT_TOOLS)[number];

/** A delegated command of Redact mode. */
function redactCommand(
  id: CommandId,
  icon: IconName | undefined,
  home: CommandHome[],
  keywords: string[],
  /** Whether it changes the document; Preview result, Next to review and Done only look, so they are never refused. */
  changes = true,
): Command {
  return delegatedCommand(id, {
    icon,
    home,
    keywords: ["redact", "redaction", "black out", "hide", "remove", ...keywords],
    noSession: "redact.unavailable",
    notInMode: "redact.unavailable",
    // A mark is an annotation: the file's permissions forbid it where they forbid comments.
    ...(changes ? { needs: "comment" as const } : { readOnly: true }),
  });
}

/** Every command Redact mode registers. */
export function redactCommands(): Command[] {
  return [
    redactCommand("redact.open", "redact", ["content-toolbar", "edit-menu"], ["mark", "review", "censor"]),
    redactCommand("redact.mark-selection", "mark-text", ["mini-toolbar"], ["mark", "selection", "censor"]),
    redactCommand("redact.mark-text", "mark-text", ["redact-toolbar"], ["mark", "text", "words"]),
    redactCommand("redact.mark-area", "mark-area", ["redact-toolbar"], ["mark", "area", "box", "rectangle"]),
    redactCommand("redact.preview", "eye", ["redact-toolbar"], ["preview", "result", "show"], false),
    redactCommand("redact.accept-all", "check", ["redact-toolbar"], ["accept", "review", "approve"]),
    redactCommand("redact.next-to-review", "arrow-down", ["redact-toolbar"], ["next", "review"], false),
    redactCommand("redact.done", "check", ["redact-toolbar"], ["done", "finish", "close"], false),
    {
      ...redactCommand("redact.on-larger-screen", "redact", ["edit-menu"], ["phone"]),
      enabled: () => laterMessage("redact.phone.reason"),
    },
  ];
}

/** Registers Redact mode's commands in `registry`; returns the function that removes them. */
export function registerRedactCommands(registry: CommandRegistry): () => void {
  const removers = redactCommands().map((command) => registry.register(command as Command<unknown>));
  return () => {
    for (const remove of removers) remove();
  };
}
