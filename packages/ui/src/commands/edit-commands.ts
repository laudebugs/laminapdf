// The edit session's commands (Paper O01, design language §8.8): Undo and Redo with their
// shortcuts, Show history and Go to step, Initial view… and the thread-part steps (O13, which
// load with these, once a document is open), and turning the current page, the one edit the reader
// makes until Organise (E2) brings the page grid. Undo, Redo and Go to step drive the session in
// the context; Show history and the page turns are the shell's, which knows the rail and the pages.
// Each has a visible home: the top bar's Undo and Redo, the web's More menu (the desktop's Edit
// menu, once it has one), the History tab. Save, Save as… and Save as optimised (Paper O02) are the
// shell's too, which plans the save, asks before one that breaks a signature, and writes the file
// through the platform; their home is the top bar's Save button and its options.

import { type EditControls, type EditSlice, inSentence, stepToRedo, stepToUndo } from "../edit/edit-controls.js";
import { blockedReason, forbiddenReason } from "../edit/outcome.js";
import { laterMessage } from "../later-messages.js";
import { message } from "../messages.js";
import type { CommandRegistry } from "./registry.js";
import type { AnyCommand, ArgsSchema, Command, CommandContext, CommandId, Shortcut } from "./types.js";

/** `true` when the session can take a call now, else why not. */
function editable(ctx: CommandContext): true | string {
  if (ctx.edits === undefined) return message("command.reason.noDocument");
  const state = ctx.edits.getState();
  return blockedReason(state.blocked) ?? true;
}

/** `editable`, then `check` on the session's state. */
function withSession(check: (state: EditSlice) => true | string) {
  return (ctx: CommandContext): true | string => {
    const ok = editable(ctx);
    return ok === true ? check((ctx.edits as EditControls).getState()) : ok;
  };
}

/** `editable`, unless the file's permissions forbid page changes (bit 11), which turning a page is. */
function pagesEditable(ctx: CommandContext): true | string {
  const ok = editable(ctx);
  if (ok !== true) return ok;
  return forbiddenReason((ctx.edits as EditControls).getState().forbidden, "organise") ?? true;
}

/**
 * Undo's keys: ⌘Z and Ctrl Z. Redo's: ⇧⌘Z on macOS; Ctrl Y and Ctrl Shift Z elsewhere. In a text
 * field the field's own undo keeps them (`fields: false`).
 */
const UNDO_KEYS: readonly Shortcut[] = [{ mac: "Mod+Z", other: "Mod+Z", scope: "global", fields: false }];
const REDO_KEYS: readonly Shortcut[] = [
  { mac: "Mod+Shift+Z", other: "Mod+Y", scope: "global", fields: false },
  { mac: "Mod+Shift+Z", other: "Mod+Shift+Z", scope: "global", fields: false, on: "other" },
];

/** A step number, for `edit.go-to-step`: 0 is the file as opened, n the state after the n-th step kept. */
function stepArgs(): ArgsSchema<number> {
  return {
    prompt: message("command.reason.stepPrompt"),
    prefixes: ["step"],
    parse: (text, ctx) => {
      const total = ctx.edits?.getState().history.steps.length ?? 0;
      const value = text.trim();
      const step = /^\d+$/.test(value) ? Number(value) : Number.NaN;
      if (Number.isInteger(step) && step >= 0 && step <= total) {
        return { ok: true, value: step, summary: message("command.arg.step", { step }) };
      }
      return { ok: false, error: message("command.reason.noStep", { value, total }) };
    },
  };
}

/** Turning the current page, a command the shell runs: it knows the page and its rotation. */
function rotateCommand(id: CommandId, icon: "rotate-left" | "rotate-right"): Command {
  return {
    id,
    title: message(`command.${id}` as Parameters<typeof message>[0]),
    keywords: ["turn", "page", "rotate"],
    group: "edit",
    icon,
    delegated: true,
    home: ["edit-menu"],
    enabled: pagesEditable,
    run: (ctx) => ctx.actions?.[id]?.(undefined),
  };
}

/**
 * Next and Previous thread part (O13), registered with the edit commands once a document is open:
 * the shell gives their handlers only while the file has article threads, so they stay out of view
 * otherwise. Their home is the Threads tab's Previous part and Next part.
 */
function threadPartCommands(): Command[] {
  return (["nav.next-thread-part", "nav.previous-thread-part"] as const).map((id) => ({
    id,
    title: laterMessage(`command.${id}`),
    icon: id === "nav.next-thread-part" ? "chevron-down" : "chevron-up",
    keywords: ["article", "bead", "thread"],
    group: "navigate",
    delegated: true,
    home: ["threads-panel"],
    enabled: (ctx) => (ctx.viewer === undefined ? message("command.reason.noDocument") : true),
    run: (ctx) => ctx.actions?.[id]?.(undefined),
  }));
}

/** An object number, for Go to object… (`go to object 14`). */
function objectArgs(): ArgsSchema<number> {
  return {
    prompt: laterMessage("inspect.goTo.prompt"),
    prefixes: ["object", "go to object"],
    parse: (text) => {
      const value = text.trim();
      const num = /^\d+$/.test(value) ? Number(value) : Number.NaN;
      return Number.isSafeInteger(num) && num > 0
        ? { ok: true, value: num, summary: laterMessage("inspect.object", { num }) }
        : { ok: false, error: laterMessage("inspect.goTo.prompt") };
    },
  };
}

/**
 * Inspect objects and Go to object… (O15), the object inspector's commands: off the main path, so
 * their homes are the More menu and the palette. The shell gives their handlers only while a
 * document is open on a screen wider than a phone's, so they stay out of view otherwise.
 */
function inspectCommands(): AnyCommand[] {
  const keywords = ["inspect", "object", "cos", "developer", "fonts", "conformance"];
  const enabled = (ctx: CommandContext) => (ctx.viewer === undefined ? message("command.reason.noDocument") : true);
  return [
    {
      id: "file.inspect-objects",
      title: laterMessage("command.file.inspect-objects"),
      icon: "structure",
      keywords,
      group: "file",
      delegated: true,
      home: ["file-menu"],
      enabled,
      run: (ctx) => ctx.actions?.["file.inspect-objects"]?.(undefined),
    },
    {
      id: "file.go-to-object",
      title: laterMessage("command.file.go-to-object"),
      icon: "arrow",
      keywords,
      group: "file",
      delegated: true,
      home: ["file-menu"],
      args: objectArgs(),
      enabled,
      run: (ctx, num: number) => ctx.actions?.["file.go-to-object"]?.(num),
    } satisfies Command<number>,
  ];
}

/** Initial view… (O13): the shell opens the dialog, which knows the document's pages. */
function initialViewCommand(): Command {
  return {
    id: "organise.initial-view",
    title: laterMessage("command.organise.initial-view"),
    icon: "view-settings",
    keywords: ["open", "opens", "zoom", "layout", "page mode", "viewer preferences"],
    group: "edit",
    delegated: true,
    home: ["edit-menu"],
    enabled: editable,
    run: (ctx) => ctx.actions?.["organise.initial-view"]?.(undefined),
  };
}

/** Check before saving…: the shell opens the check of the standards the file claims, which it planned. */
function checkClaimsCommand(): Command {
  return {
    id: "edit.check-claims",
    title: laterMessage("command.edit.check-claims"),
    icon: "certificate",
    keywords: ["pdf/a", "pdf/ua", "standard", "accessibility", "conformance", "claim", "save"],
    group: "edit",
    delegated: true,
    home: ["edit-menu"],
    // The shell hands the action over only while an edit has put a claim at risk.
    enabled: (ctx) => {
      const ok = editable(ctx);
      return ok !== true ? ok : ctx.actions?.["edit.check-claims"] === undefined ? laterMessage("claims.none") : true;
    },
    run: (ctx) => ctx.actions?.["edit.check-claims"]?.(undefined),
  };
}

/**
 * Sanitise document… (G07): the shell opens the dialog, which previews what the file holds. Its
 * homes are the More menu and the palette; from Read mode the shell switches to Edit first.
 */
function sanitiseCommand(): Command {
  return {
    id: "security.sanitise",
    title: laterMessage("command.security.sanitise"),
    keywords: ["sanitise", "sanitize", "clean", "hidden", "metadata", "scripts", "attachments", "privacy", "share"],
    group: "edit",
    icon: "eraser",
    delegated: true,
    home: ["edit-menu"],
    enabled: editable,
    run: (ctx) => ctx.actions?.["security.sanitise"]?.(undefined),
  };
}

/**
 * Protect document… and Remove protection… (G06): the shell opens their dialogs, from Read mode
 * switching to Edit first. Protect's homes are the Edit toolbar, the More menu and the palette;
 * Remove protection's the protection panel and the palette, and the shell gives its handler only
 * while the file is protected. No shortcuts.
 */
function protectCommands(): Command[] {
  return [
    {
      id: "security.protect",
      title: laterMessage("command.security.protect"),
      keywords: ["protect", "password", "encrypt", "security", "permissions", "lock", "restrict"],
      group: "edit",
      icon: "lock",
      delegated: true,
      home: ["content-toolbar", "edit-menu"],
      enabled: editable,
      run: (ctx) => ctx.actions?.["security.protect"]?.(undefined),
    },
    {
      id: "security.remove-protection",
      title: laterMessage("command.security.remove-protection"),
      keywords: ["decrypt", "unlock", "password", "remove", "security", "permissions", "unprotect"],
      group: "edit",
      icon: "lock",
      delegated: true,
      home: ["status-bar"],
      enabled: (ctx) => {
        const ok = editable(ctx);
        if (ok !== true) return ok;
        return ctx.actions?.["security.remove-protection"] === undefined ? laterMessage("remove.notProtected") : true;
      },
      run: (ctx) => ctx.actions?.["security.remove-protection"]?.(undefined),
    },
    {
      // Lifts the limits while the file is open, which changes nothing in it: open from Read mode too.
      id: "security.enter-permissions-password",
      title: laterMessage("command.security.enter-permissions-password"),
      keywords: ["permissions", "password", "owner", "limits", "unlock", "restrictions", "security"],
      group: "edit",
      icon: "lock",
      delegated: true,
      home: ["status-bar"],
      enabled: (ctx) =>
        ctx.actions?.["security.enter-permissions-password"] === undefined ? laterMessage("permit.notLimited") : true,
      run: (ctx) => ctx.actions?.["security.enter-permissions-password"]?.(undefined),
    },
  ];
}

/** The commands that open the session's own dialogs: Initial view…, Check before saving…, Sanitise document…, Protect and Remove protection. */
function sessionCommands(): Command[] {
  return [initialViewCommand(), checkClaimsCommand(), sanitiseCommand(), ...protectCommands()];
}

/** Save's keys: ⌘S and Ctrl S, in a text field too. Save as…'s: ⇧⌘S and Ctrl Shift S. */
const SAVE_KEYS: readonly Shortcut[] = [{ mac: "Mod+S", other: "Mod+S", scope: "global" }];
const SAVE_AS_KEYS: readonly Shortcut[] = [{ mac: "Mod+Shift+S", other: "Mod+Shift+S", scope: "global" }];

/** `editable`, unless a save is already writing. */
const notSaving = withSession((s) => (s.saving === true ? message("command.reason.saving") : true));

/** A save command the shell runs (`actions`). */
function saveCommand(command: Omit<Command, "group" | "delegated" | "run">): Command {
  const { id } = command;
  return { ...command, group: "file", delegated: true, run: (ctx) => ctx.actions?.[id]?.(undefined) };
}

/** Save, Save as… and Save as optimised. */
function saveCommands(): readonly Command[] {
  return [
    saveCommand({
      id: "file.save",
      icon: "save",
      // Where the browser can neither write the file nor ask where to save, Save downloads it.
      title: (ctx) => {
        const { canWriteInPlace, canSaveAsDialog } = ctx.platform.capabilities;
        return message(canWriteInPlace || canSaveAsDialog ? "command.file.save" : "command.file.save.download");
      },
      keywords: ["write", "keep", "download"],
      shortcuts: SAVE_KEYS,
      home: ["top-bar"],
      enabled: (ctx) => {
        const ok = notSaving(ctx);
        if (ok !== true) return ok;
        return (ctx.edits as EditControls).getState().history.unsaved > 0
          ? true
          : message("command.reason.nothingToSave");
      },
    }),
    saveCommand({
      id: "file.save-as",
      title: message("command.file.save-as"),
      icon: "save-as",
      keywords: ["write", "new file", "export"],
      shortcuts: SAVE_AS_KEYS,
      requires: "canSaveAsDialog",
      home: ["top-bar"],
      enabled: notSaving,
    }),
    saveCommand({
      id: "file.save-optimised",
      title: message("command.file.save-optimised"),
      icon: "compress",
      keywords: ["rewrite", "compact", "smaller"],
      home: ["top-bar"],
      enabled: notSaving,
    }),
  ];
}

/** Undo and Redo, each named by the step it takes back or does again. */
function undoRedoCommands(): readonly AnyCommand[] {
  return [
    {
      id: "edit.undo",
      // The step it takes back, as the button and the menu name it: "Undo rotate page 5".
      title: (ctx) => {
        const step = ctx.edits === undefined ? undefined : stepToUndo(ctx.edits.getState());
        return step === undefined
          ? message("command.edit.undo")
          : message("edit.undo.step", { step: inSentence(step.label) });
      },
      keywords: ["back", "revert"],
      group: "edit",
      icon: "undo",
      shortcuts: UNDO_KEYS,
      home: ["top-bar", "edit-menu"],
      // While a call runs the step isn't known yet: the session checks again when the undo's turn comes.
      enabled: withSession((s) =>
        s.busy || stepToUndo(s) !== undefined ? true : message("command.reason.nothingToUndo"),
      ),
      run: async (ctx) => {
        await ctx.edits?.undo();
      },
    },
    {
      id: "edit.redo",
      title: (ctx) => {
        const step = ctx.edits === undefined ? undefined : stepToRedo(ctx.edits.getState());
        return step === undefined
          ? message("command.edit.redo")
          : message("edit.redo.step", { step: inSentence(step.label) });
      },
      keywords: ["again"],
      group: "edit",
      icon: "redo",
      shortcuts: REDO_KEYS,
      home: ["top-bar", "edit-menu"],
      enabled: withSession((s) =>
        s.busy || stepToRedo(s) !== undefined ? true : message("command.reason.nothingToRedo"),
      ),
      run: async (ctx) => {
        await ctx.edits?.redo();
      },
    },
  ];
}

/** The edit session's commands, built in the catalogue's words. */
export function editCommands(): readonly AnyCommand[] {
  return [
    ...undoRedoCommands(),
    {
      id: "edit.history",
      title: message("command.edit.history"),
      keywords: ["undo", "changes", "steps"],
      group: "edit",
      icon: "clock",
      delegated: true,
      home: ["edit-menu", "history-panel"],
      enabled: (ctx) => (ctx.edits === undefined ? message("command.reason.noDocument") : true),
      run: (ctx) => ctx.actions?.["edit.history"]?.(undefined),
    },
    {
      id: "edit.go-to-step",
      title: message("command.edit.go-to-step"),
      icon: "forward",
      keywords: ["history", "undo", "redo"],
      group: "edit",
      home: ["history-panel"],
      args: stepArgs(),
      enabled: editable,
      run: async (ctx, step: number) => {
        await ctx.edits?.goTo(step);
      },
    } satisfies Command<number>,
    ...sessionCommands(),
    ...threadPartCommands(),
    ...inspectCommands(),
    rotateCommand("pages.rotate-right", "rotate-right"),
    rotateCommand("pages.rotate-left", "rotate-left"),
    ...saveCommands(),
  ];
}

/**
 * Registers the edit session's commands in `registry`, or `only` those, for a shell that has the
 * rest yet; returns the function that removes them.
 */
export function registerEditCommands(registry: CommandRegistry, only?: readonly CommandId[]): () => void {
  const wanted = only === undefined ? undefined : new Set(only);
  const commands = editCommands().filter((command) => wanted?.has(command.id) ?? true);
  const removers = commands.map((command) => registry.register(command));
  return () => {
    for (const remove of removers) remove();
  };
}
