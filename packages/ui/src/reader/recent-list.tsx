// The home screen's Recent list (R01): each recent document as a button, its name in Newsreader
// over a line saying it is on this device, how many pages it has and the page the reader stopped
// at, the date it was last opened at the end. A document opened from a web address says its host,
// with a link icon, in place of "This device" (ADR 0011 as amended 2026-12-12); pressing it asks the
// site again. A local document the reader can't read again without a picker says so; pressing it
// asks for the file.
// Clear list empties the list in this browser; it sits beside Continue reading when that is the
// only document. An entry whose file is gone (the desktop checks) says "File not found" in place of
// a button, with Remove beside it when the app can remove one entry; so does an entry the picker
// must find again (hasHandle false), which is still a button. The document open when the app last closed comes first, under Continue reading,
// with its page. The list is hidden when empty: a first visit needs
// no empty state.

import { Icon } from "@laminapdf/icons/react";
import { createContext, type ReactNode, useContext, useId } from "react";
import { Button as AriaButton } from "react-aria-components";
import { Button } from "../components/button.js";
import { LoadingStatus, Skeleton, Skeletons } from "../components/progress.js";
import { countMessage, message } from "../messages.js";
import type { RecentFile } from "../platform/types.js";

/** The document to continue: a recent entry and the page its reader stopped at (0-based). */
export interface ContinueReading {
  readonly entry: RecentFile;
  readonly page: number;
  readonly pageCount: number;
}

/** Props of `RecentList`. */
export interface RecentListProps {
  /** The list is still being read from storage: placeholder rows show, and the list says it is loading. */
  loading?: boolean;
  /** Newest first. */
  entries: readonly RecentFile[];
  /** An entry was pressed. */
  onOpen: (entry: RecentFile) => void;
  /** Clear list was pressed. */
  onClear: () => void;
  /** Remove was pressed on an entry whose file is missing; without it, missing entries show no Remove. */
  onRemove?: (entry: RecentFile) => void;
  /** The page (0-based) each entry's reader stopped at, by entry id, where one is kept. */
  stoppedAt?: ReadonlyMap<string, number>;
  /** The document open when the app last closed, shown first under Continue reading. */
  continueReading?: ContinueReading | undefined;
  /** The locale dates are written in. */
  locale?: string;
  /**
   * The id of the entry a document opens from or closes back into: its row carries
   * `data-document-origin`, which a view switch pairs with the document (motion.md §3).
   */
  originId?: RecentFile["id"] | undefined;
}

/** `RecentListProps.originId`, for the rows. */
const Origin = createContext<RecentFile["id"] | undefined>(undefined);

/**
 * The line under the name: where, how many pages, the page the reader stopped at (0-based,
 * `stopped`), and whether the file must be chosen again.
 */
export function recentMeta(entry: RecentFile, reopens: boolean, stopped?: number): string {
  const pages =
    entry.pages === undefined ? [] : [countMessage(entry.pages, { one: "recent.page", many: "recent.pages" })];
  const at = stopped === undefined ? [] : [message("recent.stoppedAt", { page: stopped + 1 })];
  const again = needsPicker(entry, reopens) ? [message("recent.chooseAgain")] : [];
  return [whereFrom(entry), ...pages, ...at, ...again].join(" · ");
}

/** Whether `entry` is a document opened from a web address, which reopens by asking its site. */
function isLink(entry: RecentFile): boolean {
  return entry.url !== undefined;
}

/** Whether `entry` is a local file with no kept handle, which the picker must find again. */
function needsPicker(entry: RecentFile, reopens = entry.hasHandle === true): boolean {
  return !isLink(entry) && !reopens;
}

/** The newest of `entries` that reopens without the picker: a link, or a local file with a kept handle. */
export function newestReopenable(entries: readonly RecentFile[]): RecentFile | undefined {
  return entries.find((entry) => !needsPicker(entry));
}

/** Where `entry` comes from: its site's host for a link, else this device. */
function whereFrom(entry: RecentFile): string {
  if (entry.url === undefined) return message("recent.thisDevice");
  try {
    return new URL(entry.url).host;
  } catch {
    // The list is read from storage, which another build or the user may have changed: show it as it is.
    return entry.url;
  }
}

/** One row: the name over its meta line, the date at the end. */
function Row({
  entry,
  meta,
  date,
  onOpen,
}: {
  entry: RecentFile;
  meta: string;
  date: Intl.DateTimeFormat;
  onOpen: (entry: RecentFile) => void;
}): ReactNode {
  const isOrigin = useContext(Origin) === entry.id;
  return (
    <AriaButton className="paper-recent-row" data-document-origin={isOrigin || undefined} onPress={() => onOpen(entry)}>
      <span className="paper-recent-name">{entry.name}</span>
      <span className="paper-recent-meta">
        {isLink(entry) ? <Icon name="link" size={14} /> : null}
        {meta}
      </span>
      <span className="paper-recent-date">{date.format(entry.lastOpened)}</span>
    </AriaButton>
  );
}

/** The document to continue, with its page of its page count; Clear list beside it when it is the only one. */
function ContinueSection({
  reading,
  date,
  onOpen,
  clear,
}: {
  reading: ContinueReading;
  date: Intl.DateTimeFormat;
  onOpen: (entry: RecentFile) => void;
  clear: ReactNode;
}): ReactNode {
  const { entry, page, pageCount } = reading;
  const heading = useId();
  const parts = [
    whereFrom(entry),
    message("recent.continuePage", { page: page + 1, count: pageCount }),
    ...(needsPicker(entry) ? [message("recent.chooseAgain")] : []),
  ];
  return (
    <section className="paper-recent" aria-labelledby={heading}>
      <div className="paper-recent-head">
        <h2 id={heading} className="paper-recent-title">
          {message("recent.continue")}
        </h2>
        {clear}
      </div>
      <Row entry={entry} meta={parts.join(" · ")} date={date} onOpen={onOpen} />
    </section>
  );
}

/** An entry whose file is gone: its name and "File not found", not a button, and Remove at the end. */
function MissingRow({ entry, onRemove }: { entry: RecentFile; onRemove?: (entry: RecentFile) => void }): ReactNode {
  return (
    <div className="paper-recent-row" data-missing="">
      <span className="paper-recent-name">{entry.name}</span>
      <span className="paper-recent-meta">{`${message("recent.thisDevice")} · ${message("recent.notFound")}`}</span>
      {onRemove === undefined ? null : (
        <span className="paper-recent-date">
          <Button
            variant="ghost"
            aria-label={message("recent.removeLabel", { name: entry.name })}
            onPress={() => onRemove(entry)}
          >
            {message("recent.remove")}
          </Button>
        </span>
      )}
    </div>
  );
}

/** A button for `entry` and, beside it (never inside it), a Remove: for a file the picker must find again. */
function RemovableRow({
  entry,
  meta,
  date,
  onOpen,
  onRemove,
}: {
  entry: RecentFile;
  meta: string;
  date: Intl.DateTimeFormat;
  onOpen: (entry: RecentFile) => void;
  onRemove: (entry: RecentFile) => void;
}): ReactNode {
  return (
    <div className="paper-recent-removable">
      <Row entry={entry} meta={meta} date={date} onOpen={onOpen} />
      <Button
        variant="ghost"
        aria-label={message("recent.removeLabel", { name: entry.name })}
        onPress={() => onRemove(entry)}
      >
        {message("recent.remove")}
      </Button>
    </div>
  );
}

/** One listed entry that isn't missing: a plain row, or a removable one when the picker must find the file again. */
function ListedRow({
  entry,
  meta,
  date,
  onOpen,
  onRemove,
}: {
  entry: RecentFile;
  meta: string;
  date: Intl.DateTimeFormat;
  onOpen: (entry: RecentFile) => void;
  onRemove?: (entry: RecentFile) => void;
}): ReactNode {
  return entry.hasHandle === false && !isLink(entry) && onRemove !== undefined ? (
    <RemovableRow entry={entry} meta={meta} date={date} onOpen={onOpen} onRemove={onRemove} />
  ) : (
    <Row entry={entry} meta={meta} date={date} onOpen={onOpen} />
  );
}

/** The document to continue, the recent documents, and Clear list. */
export function RecentList({
  entries,
  onOpen,
  onClear,
  onRemove,
  stoppedAt,
  continueReading,
  locale,
  loading = false,
  originId,
}: RecentListProps): ReactNode {
  return (
    <Origin value={originId}>
      <LoadingStatus loading={loading} label={message("recent.loading")} />
      {loading ? (
        <RecentSkeletons />
      ) : (
        <RecentSections
          entries={entries}
          onOpen={onOpen}
          onClear={onClear}
          {...(onRemove === undefined ? {} : { onRemove })}
          {...(stoppedAt === undefined ? {} : { stoppedAt })}
          continueReading={continueReading}
          {...(locale === undefined ? {} : { locale })}
        />
      )}
    </Origin>
  );
}

/** Placeholder rows while the list is read: a name and the line under it, as wide as a short file's. */
const SKELETON_ROWS = [
  { id: "a", name: "45%", meta: "30%" },
  { id: "b", name: "60%", meta: "25%" },
  { id: "c", name: "38%", meta: "32%" },
] as const;

/** The Recent section's placeholder: its title and three rows. */
function RecentSkeletons(): ReactNode {
  return (
    <Skeletons className="paper-recent">
      <Skeleton inlineSize="6em" />
      <div className="paper-recent-list">
        {SKELETON_ROWS.map((row) => (
          <div key={row.id} className="paper-recent-skeleton">
            <Skeleton inlineSize={row.name} />
            <Skeleton inlineSize={row.meta} />
          </div>
        ))}
      </div>
    </Skeletons>
  );
}

/** Continue reading and the Recent section, or nothing while the list is empty. */
function RecentSections({
  entries,
  onOpen,
  onClear,
  onRemove,
  stoppedAt,
  continueReading,
  locale,
}: Omit<RecentListProps, "loading" | "originId">): ReactNode {
  const heading = useId();
  const rest = entries.filter((entry) => entry.id !== continueReading?.entry.id);
  if (rest.length === 0 && continueReading === undefined) return null;
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "medium" });
  const clear = (
    <Button variant="ghost" onPress={onClear}>
      {message("recent.clear")}
    </Button>
  );
  return (
    <>
      {continueReading === undefined ? null : (
        <ContinueSection
          reading={continueReading}
          date={date}
          onOpen={onOpen}
          clear={rest.length === 0 ? clear : null}
        />
      )}
      {rest.length === 0 ? null : (
        <section className="paper-recent" aria-labelledby={heading}>
          <div className="paper-recent-head">
            <h2 id={heading} className="paper-recent-title">
              {message("recent.title")}
            </h2>
            {clear}
          </div>
          <ul className="paper-recent-list">
            {rest.map((entry) => (
              <li key={entry.id}>
                {entry.missing === true ? (
                  <MissingRow entry={entry} {...(onRemove === undefined ? {} : { onRemove })} />
                ) : (
                  <ListedRow
                    entry={entry}
                    meta={recentMeta(entry, entry.hasHandle === true, stoppedAt?.get(entry.id))}
                    date={date}
                    onOpen={onOpen}
                    {...(onRemove === undefined ? {} : { onRemove })}
                  />
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}
