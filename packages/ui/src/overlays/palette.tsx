// The command palette's shell (§7.10): a modal over the scrim, 96 px from the top, with a search
// input that keeps focus while the arrow keys move through the list (an APG combobox:
// aria-activedescendant names the active row), rows grouped under overlines, an empty state, a
// page that replaces the list for commands that ask for arguments, a chip naming the command while
// the list holds one command's choices, and a footer of hints. The app owns the commands, the
// ranking and what a query matches; the shell only shows them.

import { Icon } from "@laminapdf/icons/react";
import { type ReactNode, useEffect } from "react";
import {
  Dialog as AriaDialog,
  Autocomplete,
  Collection,
  Header,
  Input,
  ListBox,
  ListBoxItem,
  ListBoxSection,
  Modal,
  ModalOverlay,
  Text,
  TextField,
} from "react-aria-components";
import { type KeyPlatform, ShortcutChip, type ShortcutKeys } from "../components/shortcut-chip.js";
import { markModal } from "./aria-modal.js";
import { LayerScope } from "./layers.js";

/**
 * The look a swatch shows, as the attributes the tokens' CSS reads (`data-theme`, `data-palette`,
 * `data-accent`): the swatch carries them, so its ground and accent come from the stylesheet, and
 * the palettes' colour tables stay out of the startup script.
 */
export interface Swatch {
  /** The mode to show it in. */
  readonly mode: "light" | "dark";
  /** A palette's name; none for Paper. */
  readonly palette?: string;
  /** Paper's accent; none for a palette, which brings its own. */
  readonly accent?: string;
}

/** One row of the palette. */
export interface PaletteItem {
  /** Its id, passed to `onAction`. The same id may appear in two sections, as in Recent and Commands. */
  id: string;
  /** The command's title, which is also its name. */
  title: string;
  /** Where the command lives: "Edit", "View". */
  group?: string;
  /** Its shortcut, shown as a chip. */
  shortcut?: ShortcutKeys;
  /** Whether it can't run now; give `disabledReason`. */
  isDisabled?: boolean;
  /** Why it can't run now, shown in place of the group (the group stays when this is left out). */
  disabledReason?: string;
  /** The parts of the title the query matched, drawn in 600: [start, end) in UTF-16 code units, as `slice` counts them. */
  matches?: readonly (readonly [number, number])[];
  /** A choice that is a look: its ground and accent, drawn as a swatch before the title. */
  swatch?: Swatch;
  /** Whether it is the value chosen now: a tick and "Current" take the group's place. */
  isCurrent?: boolean;
}

/** A group of rows under an overline: "Recent", "Commands". */
export interface PaletteSection {
  /** Its id. */
  id: string;
  /** The overline. */
  title: string;
  /** Its rows, in order. */
  items: readonly PaletteItem[];
}

/** Props of `CommandPalette`. */
export interface CommandPaletteProps {
  /** Whether the palette is open. */
  isOpen: boolean;
  /** Called with `false` when Escape or the scrim closes it. */
  onOpenChange: (isOpen: boolean) => void;
  /** The palette's name, which the input takes too: "Commands". */
  "aria-label": string;
  /** The input's placeholder: "Type a command or search". */
  placeholder: string;
  /** The query. */
  query: string;
  /** Called as the query changes; the app filters and ranks, then passes the new `sections`. */
  onQueryChange: (query: string) => void;
  /** The rows to show, already filtered and ranked. */
  sections: readonly PaletteSection[];
  /** Called with a row's id when it is chosen with Enter or a click. */
  onAction: (id: string) => void;
  /** How shortcut chips are written: the platform the app runs on. */
  platform: KeyPlatform;
  /** Shown when no row matches: an `EmptyState`. */
  empty?: ReactNode;
  /** A page that replaces the list, for a command that needs arguments; the input then takes them. */
  page?: ReactNode;
  /** Called on Enter in the input while `page` shows: the arguments are typed, run the command. */
  onPageSubmit?: () => void;
  /** The hints along the bottom: "↑↓ to move · Enter to run". */
  footer?: ReactNode;
  /**
   * While the list holds one command's choices: its title, shown as a chip before the input and
   * naming the list, and what Backspace in the empty input does, which is go back to every command.
   */
  choosing?: {
    /** The command's title: the chip's text and the list's name. */
    readonly title: string;
    /** Called on Backspace in the empty input: back to every command. */
    readonly onBack: () => void;
  };
  /** Called with a row's id as the arrow keys or the pointer make it the active row. */
  onHighlight?: (id: string) => void;
  /** The label after a current row's tick: "Current". */
  currentLabel?: string;
}

const ESCAPE: ShortcutKeys = { mac: "Escape", other: "Escape" };

/** The command palette's shell. */
export function CommandPalette(props: CommandPaletteProps): ReactNode {
  const { isOpen, onOpenChange, "aria-label": label, placeholder, query, onQueryChange, sections, platform } = props;
  return (
    <ModalOverlay isOpen={isOpen} onOpenChange={onOpenChange} isDismissable className="paper-palette-overlay">
      <Modal className="paper-palette-frame">
        <AriaDialog className="paper-palette" aria-label={label} ref={markModal}>
          <LayerScope dismiss={() => onOpenChange(false)}>
            <Autocomplete
              // A new autocomplete, and so a new list, for each step: the active row belongs to the
              // list it was in, so the choices open with none and ↓ starts at the first. React Aria
              // also sets aria-activedescendant 500 ms after typing (useAutocomplete's
              // delayNextActiveDescendant), and an old step's pending timer would name a row that has
              // gone. Remounting cancels it, and the input's autoFocus keeps focus in it. A command's
              // arguments page needs no key of its own: with no list, React Aria sets no
              // aria-activedescendant, and the page leads only to closing the palette.
              key={props.choosing?.title ?? ""}
              inputValue={query}
              onInputChange={onQueryChange}
            >
              <TextField aria-label={label} className="paper-palette-field" autoFocus>
                <Icon name="find" size={18} />
                {props.choosing === undefined ? null : (
                  <span className="paper-palette-scope">{props.choosing.title}</span>
                )}
                {/* React Aria's autocomplete leaves the combobox role and its expanded state to us (APG combobox). */}
                <Input
                  className="paper-palette-input"
                  placeholder={placeholder}
                  role="combobox"
                  aria-expanded={props.page === undefined}
                  onKeyDown={(event) => {
                    if (event.key === "Backspace" && query === "" && props.choosing !== undefined) {
                      event.preventDefault();
                      props.choosing.onBack();
                      return;
                    }
                    if (props.page === undefined || event.key !== "Enter") return;
                    event.preventDefault();
                    props.onPageSubmit?.();
                  }}
                />
                <ShortcutChip keys={ESCAPE} platform={platform} />
              </TextField>
              {props.page ?? (
                <ListBox
                  className="paper-palette-list"
                  aria-label={props.choosing?.title ?? label}
                  // ↓ on the last row comes back to the first, and ↑ on the first goes to the last.
                  shouldFocusWrap
                  // A section the query emptied shows no overline, and no rows at all shows `empty`.
                  items={sections.filter((section) => section.items.length > 0)}
                  // The rows draw their chips for `platform`: React Aria re-renders cached rows when it changes.
                  dependencies={[platform]}
                  renderEmptyState={() => props.empty ?? null}
                >
                  {(section) => (
                    <ListBoxSection id={section.id} className="paper-palette-section">
                      <Header className="paper-palette-overline">{section.title}</Header>
                      <Collection items={section.items} dependencies={[platform]}>
                        {(item) => (
                          <Row
                            item={item}
                            section={section.id}
                            platform={platform}
                            onAction={props.onAction}
                            {...(props.onHighlight === undefined ? {} : { onHighlight: props.onHighlight })}
                            currentLabel={props.currentLabel ?? ""}
                          />
                        )}
                      </Collection>
                    </ListBoxSection>
                  )}
                </ListBox>
              )}
            </Autocomplete>
            {props.footer === undefined ? null : <div className="paper-palette-footer">{props.footer}</div>}
          </LayerScope>
        </AriaDialog>
      </Modal>
    </ModalOverlay>
  );
}

interface RowProps {
  item: PaletteItem;
  /** The section's id: with the item's, the row's key, so one command can sit in two sections. */
  section: string;
  platform: KeyPlatform;
  onAction: (id: string) => void;
  onHighlight?: (id: string) => void;
  currentLabel: string;
}

/**
 * One row: a swatch for a look, the title with its matches in 600, then the group (or why it is
 * disabled, or the tick of the current choice) and the chip.
 */
function Row({ item, section, platform, onAction, onHighlight, currentLabel }: RowProps): ReactNode {
  return (
    <ListBoxItem
      id={`${section}/${item.id}`}
      onAction={() => onAction(item.id)}
      textValue={item.title}
      className={item.swatch === undefined ? "paper-palette-row" : "paper-palette-row paper-palette-row-swatched"}
      {...(item.isDisabled === true ? { isDisabled: true } : {})}
    >
      {({ isFocused }) => (
        <>
          {onHighlight === undefined ? null : <WhenActive isActive={isFocused} onActive={() => onHighlight(item.id)} />}
          {item.swatch === undefined ? null : (
            <span
              className="paper-palette-swatch"
              aria-hidden="true"
              data-theme={item.swatch.mode}
              data-palette={item.swatch.palette}
              data-accent={item.swatch.accent}
            />
          )}
          <Text slot="label" className="paper-palette-title">
            <Matched text={item.title} matches={item.matches ?? []} />
          </Text>
          <RowMeta item={item} platform={platform} currentLabel={currentLabel} />
        </>
      )}
    </ListBoxItem>
  );
}

/**
 * What describes a row: the current choice's tick, else why it is disabled, else its group; then
 * its shortcut. display: contents lays them out in the row's grid.
 */
function RowMeta({ item, platform, currentLabel }: Pick<RowProps, "item" | "platform" | "currentLabel">): ReactNode {
  const isCurrent = item.isCurrent === true;
  let note = item.group;
  if (isCurrent) note = currentLabel;
  else if (item.isDisabled === true) note = item.disabledReason ?? item.group;
  if (note === undefined && item.shortcut === undefined) return null;
  return (
    <Text slot="description" className="paper-palette-meta">
      {note === undefined ? null : (
        <span className={isCurrent ? "paper-palette-group paper-palette-current" : "paper-palette-group"}>
          {isCurrent ? <Icon name="check" size={16} /> : null}
          {note}
        </span>
      )}
      {item.shortcut === undefined ? null : <ShortcutChip keys={item.shortcut} platform={platform} />}
    </Text>
  );
}

/** Calls `onActive` each time `isActive` turns true: the row has become the active one. */
function WhenActive({ isActive, onActive }: { isActive: boolean; onActive: () => void }): ReactNode {
  // biome-ignore lint/correctness/useExhaustiveDependencies: only the change of row matters, not a new callback
  useEffect(() => {
    if (isActive) onActive();
  }, [isActive]);
  return null;
}

/** `text` with the `matches` ranges in `<mark>`, which palette.css draws in 600; overlapping ranges merge. */
function Matched({ text, matches }: { text: string; matches: readonly (readonly [number, number])[] }): ReactNode {
  const parts: ReactNode[] = [];
  let at = 0;
  for (const [start, end] of merged(matches)) {
    if (start > at) parts.push(text.slice(at, start));
    parts.push(
      <mark key={start} className="paper-palette-match">
        {text.slice(start, end)}
      </mark>,
    );
    at = end;
  }
  if (at < text.length) parts.push(text.slice(at));
  return parts;
}

/** The ranges sorted, with empty ones dropped and overlapping or touching ones joined. */
function merged(ranges: readonly (readonly [number, number])[]): [number, number][] {
  const out: [number, number][] = [];
  for (const [start, end] of [...ranges].filter(([s, e]) => e > s).sort((a, b) => a[0] - b[0])) {
    const last = out.at(-1);
    if (last !== undefined && start <= last[1]) last[1] = Math.max(last[1], end);
    else out.push([start, end]);
  }
  return out;
}
