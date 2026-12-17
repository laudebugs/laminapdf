// Recent files (R01, plan §5): each document the reader opens is listed on the home screen, in this
// browser only, unless the user turns that off. A document opened from a web address is listed by
// its address (ADR 0011 as amended 2026-12-12), and pressing it opens that address again, so the
// site is asked only on a press. A local entry reopens from the handle kept where the browser
// allows (Chromium), else from the picker. The document open when the app last closed comes
// first, as Continue reading, with the page its reader stopped at (reading/positions.ts); every
// row says that page where one is kept. The "Storage and privacy"
// section of the Settings dialog holds the choices, the button that clears the list and every
// cached copy, and Forget reading positions.

import {
  Button,
  type CommandId,
  type ContinueReading,
  message,
  newestReopenable,
  type Platform,
  type ReaderController,
  type ReaderState,
  type RecentFile,
  RecentList,
  type SettingsRegistry,
  Switch,
  type ToastQueue,
  useSettingsSection,
  useStoreState,
} from "@laminapdf/ui";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { openAddress } from "./open/address.ts";
import { remoteUrlOf } from "./open/remote-file.ts";
import { SESSION_KEY, stoppedAt } from "./reading/positions.ts";
import type { Engine } from "./session.ts";
import { readChoices, type StorageChoices, saveChoices } from "./storage-choices.ts";

/** What the hook gives the app. */
export interface Recent {
  /** The home screen's list. */
  readonly home: ReactNode;
  /**
   * Whether the document opening, open or last closed has a row on the home screen, which it
   * grows out of and shrinks back into (docs/guidelines/motion.md §3).
   */
  readonly hasRow: boolean;
  /** `file.open-recent`, `file.clear-recent` and `file.clear-reading-positions`. */
  readonly actions: Readonly<Partial<Record<CommandId, (args: unknown) => void>>>;
}

/** What the home screen lists: the entries, the page each stopped at, and the one to continue. */
interface Listing {
  readonly entries: readonly RecentFile[];
  readonly stoppedAt: ReadonlyMap<string, number>;
  readonly continueReading: ContinueReading | undefined;
}

const NOTHING_LISTED: Listing = { entries: [], stoppedAt: new Map(), continueReading: undefined };

/** The listing from the platform's stores: each entry's kept position, and the session record's entry. */
async function readListing(platform: Platform): Promise<Listing> {
  const entries = await platform.recent.list();
  const kept = await Promise.all(
    entries.map(async (entry) => {
      if (entry.fingerprint === undefined) return undefined;
      return stoppedAt(await platform.positions.get(entry.fingerprint).catch(() => undefined));
    }),
  );
  const pages = new Map<string, number>();
  entries.forEach((entry, i) => {
    const at = kept[i];
    if (at !== undefined) pages.set(entry.id, at.page);
  });
  const session = (await platform.storage.get(SESSION_KEY).catch(() => undefined)) as
    | { recentId?: unknown }
    | undefined;
  const index = entries.findIndex((entry) => entry.id === session?.recentId);
  const entry = entries[index];
  const at = kept[index];
  return {
    entries,
    stoppedAt: pages,
    continueReading: entry === undefined || at === undefined ? undefined : { entry, ...at },
  };
}

/** The listing, kept fresh after each change here; undefined until storage is first read. */
function useListing(platform: Platform): [Listing | undefined, () => void] {
  const [listing, setListing] = useState<Listing | undefined>(undefined);
  const refresh = useCallback(() => {
    readListing(platform).then(setListing, (error: unknown) => {
      // A list that can't be read shows as empty, not as loading for ever.
      setListing((last) => last ?? NOTHING_LISTED);
      reportError(error);
    });
  }, [platform]);
  useEffect(refresh, [refresh]);
  return [listing, refresh];
}

/**
 * Lists each document as it opens, when the choices allow, and keeps the session record: the
 * listed document open now, which comes back first at the next start. A document that isn't
 * listed, or closing one, removes the record.
 */
function useRecording(
  platform: Platform,
  engine: Engine,
  state: ReaderState,
  choices: StorageChoices,
  refresh: () => void,
  onRecorded: (id: RecentFile["id"]) => void,
): void {
  const file = state.phase === "open" ? state.file : undefined;
  const pages = state.phase === "open" ? engine.getState().pages.length : 0;
  const fingerprint = state.phase === "open" ? engine.getState().fingerprint : undefined;
  // Only a document closing removes the record: the home screen at start shows it as Continue reading.
  const wasOpen = useRef(false);
  const closed = state.phase === "empty";
  useEffect(() => {
    // The home screen shows again: its pages are read afresh, after the closing document's last save.
    if (closed && wasOpen.current) platform.storage.delete(SESSION_KEY).then(refresh, reportError);
    wasOpen.current = state.phase === "open";
  }, [closed, state.phase, platform, refresh]);
  useEffect(() => {
    if (file === undefined) return;
    // Nothing is kept unless the user allows it, a linked document's address included.
    if (!choices.rememberLocal) {
      void platform.storage.delete(SESSION_KEY).catch(reportError);
      return;
    }
    // The document closed (or another opened) before its entry was written: no record for it.
    let current = true;
    const url = remoteUrlOf(file);
    const details = {
      ...(pages > 0 ? { pages } : {}),
      ...(fingerprint === undefined ? {} : { fingerprint }),
      ...(url === undefined ? {} : { url }),
    };
    const record = async () => {
      const recentId = await platform.recent.add(file, details);
      if (!current) return;
      onRecorded(recentId);
      // Coming back to the last document is part of remembering where the reader stopped.
      if (choices.rememberPositions) await platform.storage.set(SESSION_KEY, { recentId });
      else await platform.storage.delete(SESSION_KEY);
    };
    record().then(refresh, reportError);
    return () => {
      current = false;
    };
  }, [file, pages, fingerprint, choices, platform, refresh, onRecorded]);
}

/** The fingerprints of the document opening or open, and of the one last closed while none is. */
interface DocumentFingerprints {
  readonly open: string | undefined;
  readonly lastClosed: string | undefined;
}

/** The engine's document fingerprint now, and the last one it had once no document is open. */
function useDocumentFingerprints(engine: Engine): DocumentFingerprints {
  const open = useStoreState(engine, (s) => s.fingerprint);
  const [last, setLast] = useState(open);
  // React's "adjust state when a prop changes" pattern: remember each document's fingerprint.
  if (open !== undefined && open !== last) setLast(open);
  return { open, lastClosed: open === undefined ? last : undefined };
}

/**
 * The document to continue, unless it is the one just closed (`lastClosed`, its fingerprint):
 * closing removes the session record, and the listing read again without it lists the document
 * under Recent. Until that read ends, the home screen already shows it there, not under Continue
 * reading. A document opening from Continue reading stays there until the home screen goes.
 */
function continuing(listing: Listing, lastClosed: string | undefined): ContinueReading | undefined {
  const reading = listing.continueReading;
  return lastClosed !== undefined && reading?.entry.fingerprint === lastClosed ? undefined : reading;
}

/**
 * The row of the document with `fingerprint`: `knownId`'s, the entry last pressed or recorded, when
 * it is that document's, else the first entry with its fingerprint. Two copies of one file are two
 * entries with one fingerprint, and the document grows out of the one the reader pressed.
 */
function rowOf(
  entries: readonly RecentFile[],
  fingerprint: string | undefined,
  knownId: RecentFile["id"] | undefined,
): RecentFile["id"] | undefined {
  if (fingerprint === undefined) return undefined;
  const known = entries.find((e) => e.id === knownId);
  if (known?.fingerprint === fingerprint) return known.id;
  return entries.find((e) => e.fingerprint === fingerprint)?.id;
}

/** The document's row on the Recent list, and how the list learns which entry is the document's. */
interface DocumentRow {
  /** The row a document opens from and closes back into: the open document's, else the closed one's. */
  readonly originId: RecentFile["id"] | undefined;
  /** The fingerprint of the document last closed, while none is open. */
  readonly lastClosed: string | undefined;
  /** Notes an entry pressed or recorded: of two copies with one fingerprint, the reader's. */
  readonly know: (id: RecentFile["id"]) => void;
}

/** The row of the document opening, open or last closed, among `entries`. */
function useDocumentRow(engine: Engine, entries: readonly RecentFile[]): DocumentRow {
  const [knownId, know] = useState<RecentFile["id"] | undefined>(undefined);
  const { open, lastClosed } = useDocumentFingerprints(engine);
  return { originId: rowOf(entries, open ?? lastClosed, knownId), lastClosed, know };
}

/**
 * `file.open-recent`, only while an entry other than the open document's (`held`) reopens without
 * the picker: a link in every browser, a kept handle in Chromium. From the palette, with no entry
 * named, it opens the newest such entry; an id the list lacks opens nothing.
 */
function openRecentAction(
  entries: readonly RecentFile[],
  held: RecentFile["id"] | undefined,
  open: (entry: RecentFile) => void,
): Recent["actions"] {
  const newest = newestReopenable(entries.filter((entry) => entry.id !== held));
  if (newest === undefined) return {};
  return {
    "file.open-recent": (id) => {
      const entry = id === undefined ? newest : entries.find((e) => e.id === id);
      if (entry !== undefined) open(entry);
    },
  };
}

/** Reopens `entry`: a link through its address, a local file from its kept handle or the picker. */
async function reopen(entry: RecentFile, platform: Platform, reader: ReaderController) {
  // The address watcher opens it, asking first when a document with changes is open.
  if (entry.url !== undefined) {
    openAddress(window, entry.url);
    return;
  }
  const file = entry.hasHandle === true ? await platform.recent.reopen?.(entry.id) : undefined;
  return file === undefined ? reader.openFromPicker() : reader.open(file);
}

/** Props of `StorageSettings`. */
interface StorageSettingsProps {
  choices: StorageChoices;
  onChange: (choices: StorageChoices) => void;
  onClear: () => void;
  onForgetPositions: () => void;
}

/** The Storage and privacy section of the Settings dialog. */
function StorageSettings({ choices, onChange, onClear, onForgetPositions }: StorageSettingsProps): ReactNode {
  return (
    <div className="web-storage-settings">
      <Switch isSelected={choices.rememberLocal} onChange={(on) => onChange({ ...choices, rememberLocal: on })}>
        {message("storage.rememberLocal")}
      </Switch>
      <p className="web-settings-help">{message("storage.rememberLocal.help")}</p>
      <Switch isSelected={choices.rememberPositions} onChange={(on) => onChange({ ...choices, rememberPositions: on })}>
        {message("storage.rememberPositions")}
      </Switch>
      <p className="web-settings-help">{message("storage.rememberPositions.help")}</p>
      <Button onPress={onForgetPositions}>{message("storage.forgetPositions")}</Button>
      <p className="web-settings-help">{message("storage.forgetPositions.help")}</p>
      <Button onPress={onClear}>{message("storage.clear")}</Button>
      <p className="web-settings-help">{message("storage.clear.help")}</p>
    </div>
  );
}

/**
 * Recent files: recorded as documents open, listed on the home screen, reopened on a press, and
 * the Storage and privacy settings; `clearCache` empties the cached copies of documents too.
 */
export function useRecent(
  platform: Platform,
  engine: Engine,
  state: ReaderState,
  registry: SettingsRegistry,
  toasts: ToastQueue,
  clearCache: () => Promise<void>,
): Recent {
  const [choices, setChoices] = useState(readChoices);
  const [loadedListing, refresh] = useListing(platform);
  const listing = loadedListing ?? NOTHING_LISTED;
  const { entries } = listing;
  const { originId, lastClosed, know } = useDocumentRow(engine, entries);
  useRecording(platform, engine, state, choices, refresh, know);
  const clear = useCallback(
    async (all: boolean) => {
      await platform.recent.clear();
      await platform.storage.delete(SESSION_KEY);
      if (all) {
        await clearCache();
        await platform.positions.clear();
      }
      refresh();
    },
    [platform, clearCache, refresh],
  );
  const forgetPositions = useCallback(async () => {
    await platform.positions.clear();
    await platform.storage.delete(SESSION_KEY);
    refresh();
  }, [platform, refresh]);
  const forgetWithToast = () =>
    void forgetPositions().then(() => toasts.add({ message: message("storage.positionsForgotten") }), reportError);
  const change = (next: StorageChoices) => {
    setChoices(next);
    saveChoices(next);
    // Turning it off forgets the list and the kept copies, so nothing it allowed outlives it (a
    // copy open now goes when its document closes, or at the next Clear).
    if (!next.rememberLocal) void clear(true).catch(reportError);
    // Turning positions off forgets every one, and none is written while it stays off.
    if (!next.rememberPositions) void forgetPositions().catch(reportError);
  };
  const clearWithToast = () =>
    void clear(true).then(() => toasts.add({ message: message("storage.cleared") }), reportError);
  useStorageSection(registry, choices, {
    onChange: change,
    onClear: clearWithToast,
    onForgetPositions: forgetWithToast,
  });
  const open = (entry: RecentFile) => {
    know(entry.id);
    void reopen(entry, platform, engine.reader).catch(reportError);
  };
  return {
    home: (
      <RecentList
        loading={loadedListing === undefined}
        entries={entries}
        stoppedAt={listing.stoppedAt}
        continueReading={choices.rememberPositions ? continuing(listing, lastClosed) : undefined}
        onOpen={open}
        onClear={() => void clear(false).catch(reportError)}
        originId={originId}
      />
    ),
    hasRow: originId !== undefined,
    actions: {
      "file.clear-recent": () => void clear(false).catch(reportError),
      "file.clear-reading-positions": forgetWithToast,
      // The open document's own entry would reopen what is already open: nothing to do.
      ...openRecentAction(entries, state.phase === "empty" ? undefined : originId, open),
    },
  };
}

/** Settings' Storage and privacy section, with its summary for a phone's list of sections. */
function useStorageSection(
  registry: SettingsRegistry,
  choices: StorageChoices,
  actions: Omit<StorageSettingsProps, "choices">,
): void {
  useSettingsSection(
    registry,
    "storage",
    message("storage.title"),
    () => <StorageSettings choices={choices} {...actions} />,
    { shows: [choices], summary: () => storageSummary(choices) },
  );
}

/** What the storage choices are, in one line for a phone's list of Settings sections. */
function storageSummary({ rememberLocal, rememberPositions }: StorageChoices): string {
  if (rememberLocal && rememberPositions) return message("storage.summary.both");
  if (rememberLocal) return message("storage.summary.files");
  return message(rememberPositions ? "storage.summary.positions" : "storage.summary.none");
}
