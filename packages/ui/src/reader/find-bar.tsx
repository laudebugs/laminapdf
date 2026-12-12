// The find bar (R05, design language §7.30): in the secondary-toolbar slot, `role="search"`. A
// 300 px field searches as you type, with the count inside it ("3 of 9", "40+" while counting,
// "No matches"), then Previous and Next, Match case and Whole words, a note on the pages searched,
// and Close. Previous and Next run the registry's find commands, so Enter, Shift+Enter, F3,
// Shift+F3 and the palette do the same; Escape in the bar closes it. The count is a polite live
// region, announced at most once a second while results stream in. Focus starts in the field and
// goes back to where it was when the bar closes. Find comes in as a shape, like the viewer: the
// viewer's `viewer.find` fits.

import { type KeyboardEvent, type ReactNode, type RefObject, useEffect, useId, useRef, useState } from "react";
import { Input } from "react-aria-components";
import { useCommand } from "../commands/react.js";
import { Button, IconButton } from "../components/button.js";
import { ToggleButton } from "../components/toggle.js";
import { message } from "../messages.js";
import { type ExternalStore, useStoreState } from "../state/hooks.js";

/** How find compares text. */
export interface FindOptionsSlice {
  readonly matchCase?: boolean;
  readonly wholeWords?: boolean;
}

/** The part of find's state the bar shows. */
export interface FindSlice {
  readonly query: string;
  readonly options: FindOptionsSlice;
  readonly total: number;
  readonly current: number | undefined;
  readonly searched: number;
  readonly pageCount: number;
  readonly done: boolean;
  readonly pagesWithoutText: number;
}

/** What a replace did, as the bar says it. */
export interface ReplaceSummary {
  readonly replaced: number;
  /** Matches that can't be replaced and stayed as they were. */
  readonly skipped: number;
}

/** Replacing as the bar drives it; given for a document that can be edited. */
export interface ReplaceControls {
  /** Replaces every match of `query` as `options` search with `replacement`, in one step to undo. */
  replaceAll(query: string, options: FindOptionsSlice, replacement: string): Promise<ReplaceSummary>;
}

/** Find as the bar drives it: `viewer.find` fits. */
export interface FindControls extends ExternalStore<FindSlice> {
  /** Searches for `query` with `options`, replacing any search under way; an empty query clears. */
  find(query: string, options?: FindOptionsSlice): void;
}

/** How long typing pauses before a search starts, in ms. */
const DEBOUNCE = 150;
/** The shortest time between two announcements of the count, in ms. */
const ANNOUNCE_EVERY = 1000;

/** The count inside the field: "3 of 9", "40+" while counting, "No matches"; empty while idle. */
export function findCount(state: FindSlice): string {
  if (state.query.trim() === "") return "";
  if (state.total === 0) return state.done ? message("find.none") : message("find.counting");
  if (!state.done) return message("find.more", { total: state.total });
  // Once every page is searched with a match, the first one found is current.
  return message("find.of", { current: (state.current ?? 0) + 1, total: state.total });
}

/** The note after the toggles: the pages searched so far, and those with no text. */
export function findNote(state: FindSlice): string {
  if (state.query.trim() === "") return "";
  const searched = state.done
    ? message("find.searchedAll", { pages: state.pageCount })
    : message("find.searching", { searched: state.searched, pages: state.pageCount });
  if (state.pagesWithoutText === 0) return searched;
  const noText =
    state.pagesWithoutText === 1
      ? message("find.noTextOne")
      : message("find.noText", { pages: state.pagesWithoutText });
  return `${searched} · ${noText}`;
}

/** The count, announced politely and at most once a second. */
function useAnnounced(text: string): string {
  const [said, setSaid] = useState(text);
  const last = useRef(0);
  useEffect(() => {
    const wait = Math.max(0, last.current + ANNOUNCE_EVERY - Date.now());
    const timer = setTimeout(() => {
      last.current = Date.now();
      setSaid(text);
    }, wait);
    return () => clearTimeout(timer);
  }, [text]);
  return said;
}

/**
 * The field's focus: it starts there, goes back there when `focusRequest` changes (`find.open`
 * again), and returns where it was when the bar goes.
 */
function useFieldFocus(field: RefObject<HTMLInputElement | null>, focusRequest: number): void {
  useEffect(() => {
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : undefined;
    field.current?.focus();
    field.current?.select();
    return () => {
      if (before?.isConnected === true) before.focus();
    };
  }, [field]);
  useEffect(() => {
    if (focusRequest === 0) return;
    field.current?.focus();
    field.current?.select();
  }, [field, focusRequest]);
}

/** Searches for `draft` once typing pauses. */
function useSearchAsYouType(find: FindControls, draft: string): void {
  useEffect(() => {
    if (draft === find.getState().query) return;
    const timer = setTimeout(() => find.find(draft, find.getState().options), DEBOUNCE);
    return () => clearTimeout(timer);
  }, [draft, find]);
}

/** Escape anywhere in the bar closes it. */
function closeOnEscape(e: KeyboardEvent, onClose: () => void): void {
  if (e.key !== "Escape") return;
  e.preventDefault();
  e.stopPropagation();
  onClose();
}

/** Props of `FindBar`. */
export interface FindBarProps {
  readonly find: FindControls;
  /** Close was pressed, or Escape in the bar: the app closes find and unmounts the bar. */
  readonly onClose: () => void;
  /** Change it to put the focus back in the field, its text selected (`find.open` again). */
  readonly focusRequest?: number;
  /** Replacing, for a document that can be edited: the bar then has a Replace row. */
  readonly replace?: ReplaceControls | undefined;
}

/** The find bar. Mount it while find is open; closing unmounts it. */
export function FindBar({ find, onClose, focusRequest = 0, replace }: FindBarProps): ReactNode {
  const state = useStoreState(find, (s) => s);
  const [draft, setDraft] = useState(state.query);
  const field = useRef<HTMLInputElement>(null);
  const counted = useId();
  const next = useCommand("find.next");
  const previous = useCommand("find.previous");
  useFieldFocus(field, focusRequest);
  useSearchAsYouType(find, draft);
  const count = findCount(state);
  const announced = useAnnounced(count);
  const none = state.done && state.total === 0;
  const [showReplace, setShowReplace] = useState(false);
  const replaceRow = useId();
  // A toggle searches again at once, with the text typed so far.
  const toggle = (key: "matchCase" | "wholeWords") => {
    const options = { ...state.options, [key]: state.options[key] !== true };
    find.find(draft, options);
  };
  return (
    <search
      className="paper-find-bar"
      aria-label={message("find.label")}
      data-shortcut-scope="find-field"
      onKeyDown={(e) => closeOnEscape(e, onClose)}
    >
      <span className="paper-find-field">
        <Input
          ref={field}
          className="paper-find-input"
          aria-label={message("find.label")}
          aria-describedby={counted}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          spellCheck={false}
          autoComplete="off"
        />
        <span id={counted} className="paper-find-count" aria-hidden="true">
          {count}
        </span>
      </span>
      <IconButton
        icon="chevron-up"
        label={message("command.find.previous")}
        isDisabled={state.total === 0}
        onPress={() => previous.run()}
      />
      <IconButton
        icon="chevron-down"
        label={message("command.find.next")}
        isDisabled={state.total === 0}
        onPress={() => next.run()}
      />
      <span className="paper-find-divider" aria-hidden="true" />
      <ToggleButton
        icon="match-case"
        isSelected={state.options.matchCase === true}
        onChange={() => toggle("matchCase")}
      >
        {message("find.matchCase")}
      </ToggleButton>
      <ToggleButton
        icon="whole-words"
        isSelected={state.options.wholeWords === true}
        onChange={() => toggle("wholeWords")}
      >
        {message("find.wholeWords")}
      </ToggleButton>
      <span className="paper-find-note" data-none={none || undefined}>
        {findNote(state)}
      </span>
      {replace === undefined ? null : (
        <ToggleButton icon="replace" isSelected={showReplace} onChange={setShowReplace} aria-controls={replaceRow}>
          {message("find.replace.toggle")}
        </ToggleButton>
      )}
      <IconButton icon="close" label={message("find.close")} onPress={onClose} />
      <span className="paper-visually-hidden" role="status" aria-live="polite">
        {announced}
      </span>
      {replace !== undefined && showReplace ? (
        <ReplaceRow id={replaceRow} find={find} query={draft} replace={replace} />
      ) : null}
    </search>
  );
}

/** The Replace row: the text to put in place of each match, Replace all and what it did. */
function ReplaceRow({
  id,
  find,
  query,
  replace,
}: {
  readonly id: string;
  readonly find: FindControls;
  readonly query: string;
  readonly replace: ReplaceControls;
}): ReactNode {
  const [replacement, setReplacement] = useState("");
  const [outcome, setOutcome] = useState("");
  const [working, setWorking] = useState(false);
  const total = useStoreState(find, (s) => s.total);
  // Both: the count lags a query just typed, and an empty query has nothing to replace.
  const canReplace = !working && total > 0 && query.trim() !== "";
  const run = async () => {
    setWorking(true);
    setOutcome(message("find.replace.working"));
    const options = find.getState().options;
    const result = await replace.replaceAll(query, options, replacement).then(
      (done) => describeReplace(done),
      (error: unknown) =>
        message("find.replace.failed", { reason: error instanceof Error ? error.message : String(error) }),
    );
    setOutcome(result);
    setWorking(false);
    // The old words are gone: search again so the count and the highlights follow.
    find.find(query, options);
  };
  return (
    <div id={id} className="paper-find-replace">
      <Input
        className="paper-find-input paper-find-replace-input"
        aria-label={message("find.replace.with")}
        value={replacement}
        onChange={(e) => setReplacement(e.target.value)}
        spellCheck={false}
        autoComplete="off"
      />
      <Button isDisabled={!canReplace} onPress={() => void run()}>
        {message("find.replace.all")}
      </Button>
      <span className="paper-find-note" role="status" aria-live="polite">
        {outcome}
      </span>
    </div>
  );
}

/** What a replace says it did. */
export function describeReplace({ replaced, skipped }: ReplaceSummary): string {
  if (replaced === 0) return message("find.replace.nothing");
  return skipped === 0
    ? message("find.replace.done", { count: replaced })
    : message("find.replace.doneSkipped", { count: replaced, skipped });
}
