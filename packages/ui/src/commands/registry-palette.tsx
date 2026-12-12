// The command palette over the registry (ADR 0024 §3): Cmd/Ctrl+K opens it; it ranks the
// commands this shell has by title and keywords, recent ones first, with each row's shortcut and
// disabled ones showing why; it parses arguments inline (`go to 12`, `zoom 150`), and a command
// that needs them and got none pushes a page that asks. A command that takes one of a fixed few
// lists them instead: its name as a chip in the field, its choices as rows with the current
// one ticked, the highlighted one previewed where the command can. The shell (`CommandPalette`)
// draws it.

import { type ReactNode, useEffect, useRef, useState } from "react";
import { EmptyState } from "../components/empty-state.js";
import { message } from "../messages.js";
import { CommandPalette, type PaletteItem, type PaletteSection } from "../overlays/palette.js";
import { RecentCommands, rankCommands } from "./rank.js";
import { chipKeys, useCommands } from "./react.js";
import type { CommandRegistry } from "./registry.js";
import type { AnyCommand, CommandContext, CommandId } from "./types.js";

/** Props of `RegistryPalette`. */
export interface RegistryPaletteProps {
  /** Whether the palette is open. */
  readonly isOpen: boolean;
  /** Called when the palette asks to open or close: a shortcut, Escape, or a command chosen. */
  readonly onOpenChange: (isOpen: boolean) => void;
  /** Where recent commands are kept; one on this device's local storage by default. */
  readonly recent?: RecentCommands;
  /** A command to ask the arguments of as soon as the palette opens, as a shortcut for it does. */
  readonly ask?: CommandId;
}

/** A row's id for an inline argument: the command's id, then what was typed after it. */
const INLINE = "::";

/** A title without its trailing ellipsis: "Go to page…" asks, "Go to page: 12" answers. */
const bare = (title: string) => title.replace(/…$/, "");

/** What follows one of `phrases` and a space at the start of `query`, without regard to case. */
function argumentText(query: string, phrases: readonly string[]): string | undefined {
  const lower = query.toLocaleLowerCase();
  for (const phrase of phrases) {
    const start = `${phrase.toLocaleLowerCase()} `;
    if (lower.startsWith(start) && query.length > start.length) return query.slice(start.length).trim();
  }
  return undefined;
}

/** The registry and the context its commands are read in. */
interface Scope {
  readonly registry: CommandRegistry;
  readonly context: CommandContext;
}

/** `command` as a palette row: disabled with its reason, or with its prompt for a secret argument. */
function paletteItem({ registry, context }: Scope, command: AnyCommand, extra: Partial<PaletteItem> = {}): PaletteItem {
  const availability = registry.availability(command.id, context);
  const shortcut = chipKeys(command, context);
  const reason =
    availability.state === "disabled"
      ? availability.reason
      : command.args?.secret === true
        ? command.args.prompt
        : undefined;
  return {
    id: command.id,
    title: registry.title(command, context),
    group: message(`commandGroup.${command.group}`),
    ...(shortcut === undefined ? {} : { shortcut }),
    ...(reason === undefined ? {} : { isDisabled: true, disabledReason: reason }),
    ...extra,
  };
}

/** A row for each command whose arguments `query` types inline: its summary, or why they don't parse. */
function inlineRows(scope: Scope, shown: readonly AnyCommand[], query: string): PaletteItem[] {
  const titles = shown.map((command) => scope.registry.title(command, scope.context).toLocaleLowerCase());
  return shown.flatMap((command) => {
    if (command.args === undefined || command.args.secret === true) return [];
    const title = scope.registry.title(command, scope.context);
    const text = argumentText(query, [bare(title), ...(command.args.prefixes ?? [])]);
    if (text === undefined) return [];
    const parsed = command.args.parse(text, scope.context);
    // "zoom in" starts Zoom in's title: that is a search for it, not arguments gone wrong.
    if (!parsed.ok && titles.some((t) => t.startsWith(query.trim().toLocaleLowerCase()))) return [];
    const row = paletteItem(scope, command, {
      id: `${command.id}${INLINE}${text}`,
      title: parsed.ok ? message("palette.argRow", { title: bare(title), summary: parsed.summary }) : title,
    });
    return [parsed.ok || row.isDisabled === true ? row : { ...row, isDisabled: true, disabledReason: parsed.error }];
  });
}

/** The palette's sections for `query`: inline-argument rows, then the ranked commands; Recent first when empty. */
function paletteSections(
  scope: Scope,
  shown: readonly AnyCommand[],
  query: string,
  recent: readonly string[],
): PaletteSection[] {
  const rankable = shown.map((command) => ({
    id: command.id,
    title: scope.registry.title(command, scope.context),
    keywords: command.keywords ?? [],
    command,
  }));
  const ranked = rankCommands(query, rankable, recent).map(({ item, ranges }) =>
    paletteItem(scope, item.command, { matches: ranges }),
  );
  const commands = message("palette.commands");
  if (query.trim() !== "")
    return [{ id: "commands", title: commands, items: [...inlineRows(scope, shown, query), ...ranked] }];
  const recents = recent.flatMap((id) =>
    shown.filter((command) => command.id === id).map((c) => paletteItem(scope, c)),
  );
  return [
    { id: "recent", title: message("palette.recent"), items: recents },
    { id: "commands", title: commands, items: ranked },
  ];
}

/** Whether `command` can't run until it is given arguments, which the palette then asks for or lists. */
function needsArguments(command: AnyCommand | undefined): boolean {
  const args = command?.args;
  return args !== undefined && args.optional !== true && args.secret !== true;
}

/**
 * The list while `command`'s choices show: each choice the query matches, by its name, the one
 * chosen now ticked. A row's id is an inline-argument row's, so choosing it runs the command with
 * that choice as its typed text.
 */
function choiceSections(scope: Scope, command: AnyCommand, query: string): PaletteSection[] {
  const args = command.args;
  if (args?.choices === undefined) return [];
  const current = command.checked?.(scope.context);
  const named = args.choices.map((value) => {
    // A listed choice always parses: choiceArgs' summary is the choice's name in the catalogue.
    const parsed = args.parse(value, scope.context);
    return { id: value, title: parsed.ok ? parsed.summary : value };
  });
  const items = rankCommands(query, named).map(({ item, ranges }) => ({
    id: `${command.id}${INLINE}${item.id}`,
    title: item.title,
    matches: ranges,
    ...(item.id === current ? { isCurrent: true } : {}),
    ...(args.swatch === undefined ? {} : { swatch: args.swatch(item.id) }),
  }));
  return [{ id: "choices", title: scope.registry.title(command, scope.context), items }];
}

/** A row id as the command's id and, for an inline-argument row, the text typed after it. */
function parseRowId(id: string): [CommandId, string | undefined] {
  const at = id.indexOf(INLINE);
  return at < 0 ? [id as CommandId, undefined] : [id.slice(0, at) as CommandId, id.slice(at + INLINE.length)];
}

/** The page a command that needs arguments pushes: its title, what to type, and why the last try failed. */
function ArgumentsPage({
  title,
  prompt,
  error,
}: {
  title: string;
  prompt: string;
  error: string | undefined;
}): ReactNode {
  return (
    <div className="paper-palette-page">
      <p className="paper-palette-page-title">{title}</p>
      <p className="paper-palette-page-prompt">{prompt}</p>
      {error === undefined ? null : (
        <p className="paper-palette-page-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

/** What the palette shows: every command, a page asking for arguments, or one command's choices. */
type Step = "commands" | "asking" | "choosing";

/** The hints, and the result count for screen readers while a list shows. */
function Footer({ step, count }: { step: Step; count: number }): ReactNode {
  const hints = { commands: "palette.footer", asking: "palette.pageFooter", choosing: "palette.choiceFooter" } as const;
  const counted =
    step === "choosing"
      ? message(count === 1 ? "palette.choiceCountOne" : "palette.choiceCount", { count })
      : message(count === 1 ? "palette.countOne" : "palette.count", { count });
  return (
    <>
      <span>{message(hints[step])}</span>
      <span className="paper-visually-hidden" role="status">
        {step === "asking" ? "" : counted}
      </span>
    </>
  );
}

/** Every command the palette can show, ranked for `query`. */
function commandSections(scope: Scope, query: string, recent: RecentCommands): PaletteSection[] {
  // Worked out on each render: a few dozen commands, and their availability follows the reader.
  const { registry, context } = scope;
  const shown = registry.list().filter((command) => registry.availability(command.id, context).state !== "hidden");
  return paletteSections(scope, shown, query, recent.list());
}

/** The step the palette is at, and the list it shows: none while the arguments page shows. */
function shownList(
  scope: Scope,
  { argumentStep, choiceStep }: { argumentStep: ArgumentsStep; choiceStep: ChoiceStep },
  query: string,
  recent: RecentCommands,
): { step: Step; sections: PaletteSection[] } {
  if (argumentStep.page !== undefined) return { step: "asking", sections: [] };
  if (choiceStep.command !== undefined)
    return { step: "choosing", sections: choiceSections(scope, choiceStep.command, query) };
  return { step: "commands", sections: commandSections(scope, query, recent) };
}

/** The choice step's state and what the palette does with it. */
interface ChoiceStep {
  /** The command whose choices the list holds, while the step shows. */
  readonly command: AnyCommand | undefined;
  /** That command's title, for the chip and the list's name. */
  readonly title: string | undefined;
  readonly open: (id: CommandId) => void;
  /** Previews the choice on the row `rowId`, if the command can. */
  readonly preview: (rowId: string) => void;
  /**
   * The query changed to `query`: if the previewed row no longer matches it, puts back the look the
   * preview replaced. A row that still matches keeps its preview, so typing doesn't flash the old look.
   */
  readonly refilter: (query: string) => void;
  /** Leaves the step; the look it previewed goes back. */
  readonly leave: () => void;
  /** Ends the preview without putting the old look back: the command about to run sets the previewed look, and restoring the old one first would make the window flash. */
  readonly keepPreview: () => void;
}

/**
 * The choice step: the command whose choices the list holds, and the look its highlighted choice
 * previews, put back when the step ends without a choice.
 */
function useChoiceStep({ registry, context }: Scope): ChoiceStep {
  const [id, setId] = useState<CommandId | undefined>(undefined);
  const undoPreview = useRef<(() => void) | undefined>(undefined);
  const previewedRow = useRef<string | undefined>(undefined);
  const command = id === undefined ? undefined : registry.get(id);
  const undo = () => {
    undoPreview.current?.();
    undoPreview.current = undefined;
    previewedRow.current = undefined;
  };
  // A palette that goes away mid-step (its window's document closed) leaves no preview behind. The
  // ref is read at unmount on purpose: it holds the preview showing then, not the one at mount.
  useEffect(() => () => undoPreview.current?.(), []);
  return {
    command,
    title: command === undefined ? undefined : registry.title(command, context),
    open: (next: CommandId) => setId(next),
    preview: (rowId: string) => {
      const preview = command?.args?.preview;
      const [, value] = parseRowId(rowId);
      if (preview === undefined || value === undefined) return;
      undo();
      undoPreview.current = preview(value);
      previewedRow.current = rowId;
    },
    refilter: (query: string) => {
      if (command === undefined || previewedRow.current === undefined) return;
      const listed = choiceSections({ registry, context }, command, query).flatMap((section) => section.items);
      if (!listed.some((item) => item.id === previewedRow.current)) undo();
    },
    leave: () => {
      undo();
      setId(undefined);
    },
    keepPreview: () => {
      undoPreview.current = undefined;
    },
  };
}

/** The arguments page's state and what the palette does with it. */
interface ArgumentsStep {
  /** The arguments of the command the page asks for, while it shows. */
  readonly args: AnyCommand["args"];
  readonly open: (id: CommandId) => void;
  readonly leave: () => void;
  /** The query changed: an error about the old text no longer applies. */
  readonly retype: () => void;
  /** Runs the command with `query` through `run`, or says why `query` doesn't parse. */
  readonly submit: (query: string, run: (id: CommandId, text: string) => void) => void;
  /** The page, while the step shows. */
  readonly page: ReactNode | undefined;
}

/**
 * The arguments page: the command it asks for, why the last try didn't parse, and Enter, which
 * runs it once the typed text parses.
 */
function useArgumentsStep({ registry, context }: Scope, ask: CommandId | undefined): ArgumentsStep {
  const [asking, setAsking] = useState<{ id: CommandId; error?: string } | undefined>(undefined);
  // An open palette asked for a command's arguments (its shortcut): the step shows at once.
  useEffect(() => {
    if (ask !== undefined) setAsking({ id: ask });
  }, [ask]);
  const command = asking === undefined ? undefined : registry.get(asking.id);
  const args = command?.args;
  return {
    args,
    open: (id: CommandId) => setAsking({ id }),
    leave: () => setAsking(undefined),
    retype: () => {
      if (asking?.error !== undefined) setAsking({ id: asking.id });
    },
    submit: (query: string, run: (id: CommandId, text: string) => void) => {
      if (command === undefined || args === undefined) return;
      const parsed = args.parse(query, context);
      if (parsed.ok) run(command.id, query);
      else setAsking({ id: command.id, error: parsed.error });
    },
    page:
      command === undefined || args === undefined ? undefined : (
        <ArgumentsPage title={registry.title(command, context)} prompt={args.prompt} error={asking?.error} />
      ),
  };
}

/** The palette over the provider's registry. */
export function RegistryPalette({ isOpen, onOpenChange, recent: given, ask }: RegistryPaletteProps): ReactNode {
  const { registry, context, keys } = useCommands();
  const scope = { registry, context };
  const [recent] = useState(() => given ?? new RecentCommands());
  const [query, setQuery] = useState("");
  const argumentStep = useArgumentsStep(scope, isOpen ? ask : undefined);
  const choiceStep = useChoiceStep(scope);
  const close = () => {
    choiceStep.leave();
    argumentStep.leave();
    onOpenChange(false);
    setQuery("");
  };
  const run = (id: CommandId, text?: string) => {
    choiceStep.keepPreview();
    close();
    recent.add(id);
    registry.run(id, context, text === undefined ? {} : { text }).catch(() => undefined);
  };
  const { step, sections } = shownList(scope, { argumentStep, choiceStep }, query, recent);
  const onAction = (id: string) => {
    const [commandId, text] = parseRowId(id);
    const command = registry.get(commandId);
    if (text !== undefined) return run(commandId, text);
    setQuery("");
    if (!needsArguments(command)) return run(commandId);
    if (command?.args?.choices !== undefined) return choiceStep.open(commandId);
    argumentStep.open(commandId);
  };
  // The last section is the one counted: every command (after Recent), or the choices.
  const count = sections.at(-1)?.items.length ?? 0;
  const placeholder =
    argumentStep.args?.prompt ?? message(step === "choosing" ? "palette.choicePlaceholder" : "palette.placeholder");
  return (
    <CommandPalette
      isOpen={isOpen}
      onOpenChange={(open) => (open ? onOpenChange(true) : close())}
      aria-label={message("reader.commands")}
      placeholder={placeholder}
      query={query}
      onQueryChange={(next) => {
        setQuery(next);
        argumentStep.retype();
        choiceStep.refilter(next);
      }}
      sections={sections}
      onAction={onAction}
      platform={keys}
      empty={<EmptyState title={message("palette.empty")} headingLevel={2} />}
      {...(argumentStep.page === undefined
        ? {}
        : { page: argumentStep.page, onPageSubmit: () => argumentStep.submit(query, run) })}
      footer={<Footer step={step} count={count} />}
      currentLabel={message("palette.current")}
      onHighlight={choiceStep.preview}
      {...(choiceStep.title === undefined
        ? {}
        : {
            choosing: {
              title: choiceStep.title,
              onBack: () => {
                setQuery("");
                choiceStep.leave();
              },
            },
          })}
    />
  );
}
