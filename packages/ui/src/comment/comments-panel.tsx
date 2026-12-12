// The Comments panel (Paper C04): the right dock's list of every comment as threads, grouped by
// page. A header with the counts and Close; a search field, the Filter menu (status, author, type,
// as checkbox items with counts) whose choices show as chips, and the sort. Each thread's header
// goes to its comment; the thread open shows its replies, Reply, Mark as checked and Status.
// Ticking threads shows a footer to set their status or delete them, after a question.

import type { IconName } from "@laminapdf/icons";
import { Icon } from "@laminapdf/icons/react";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import {
  Button as AriaButton,
  Menu as AriaMenu,
  Popover as AriaPopover,
  Header,
  MenuItem,
  MenuSection,
  MenuTrigger,
  Text,
} from "react-aria-components";
import { Button, IconButton } from "../components/button.js";
import { Checkbox } from "../components/choice.js";
import { EmptyState } from "../components/empty-state.js";
import { Select, TextInput } from "../components/field.js";
import { Notice } from "../components/notice.js";
import { LoadingStatus, Skeleton, Skeletons } from "../components/progress.js";
import type { KeyPlatform } from "../components/shortcut-chip.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import { Menu, type MenuEntry, POPOVER_LAYER } from "../overlays/popover.js";
import { QuestionDialog } from "../overlays/question-dialog.js";
import {
  type CommentThreadActions,
  CommentThreadDetail,
  CommentThreadHeading,
  type CommentThreadItem,
  CommentThreadSummary,
  ReplyCount,
  STATUS_CHOICES,
  type StatusChoice,
} from "./comment-thread.js";

/** How the threads are ordered. */
export type CommentSort = "page" | "newest" | "author";

/** The orders, as the sort lists them. */
export const COMMENT_SORTS: readonly CommentSort[] = ["page", "newest", "author"];

/** The threads of one page, or of every page when the sort isn't by page. */
export interface CommentPageGroup {
  /** Its heading, "Page 3"; none for a list that isn't grouped. */
  readonly title: string | undefined;
  readonly threads: readonly CommentThreadItem[];
}

/** One choice of the Filter menu, with how many threads it matches. */
export interface CommentFilterOption {
  readonly id: string;
  readonly label: string;
  readonly count: number;
  readonly on: boolean;
}

/** One group of the Filter menu. */
export interface CommentFilterSection {
  readonly id: string;
  readonly label: string;
  readonly options: readonly CommentFilterOption[];
}

/** Props of `CommentsPanel`. */
export interface CommentsPanelProps {
  /** The threads are still being read: the panel shows placeholder cards and says it is loading. */
  readonly loading?: boolean;
  /** The threads in the file that show on screen, and how many of them are open. */
  readonly total: number;
  readonly open: number;
  /** How many more threads are hidden: listed with a mark, and left out of `total` and `open`. */
  readonly hiddenCount?: number;
  /** The groups shown, after the search and the filters. */
  readonly groups: readonly CommentPageGroup[];
  /** The search field's text. */
  readonly query: string;
  /** Called with the search field's new text. */
  readonly onQuery: (query: string) => void;
  /** How the threads are ordered. */
  readonly sort: CommentSort;
  /** Called with the order chosen. */
  readonly onSort: (sort: CommentSort) => void;
  readonly filters: readonly CommentFilterSection[];
  /** Turns filter choice `option` of `section` on or off. */
  readonly onFilter: (section: string, option: string, on: boolean) => void;
  /** Turns every filter off and empties the search. */
  readonly onClearFilters: () => void;
  /** The thread shown open: the comment selected on the page. */
  readonly expanded: string | undefined;
  /** The control a command asked to focus (search, Filter, the sort, the open thread's Reply), and when. */
  readonly focus: { readonly target: "search" | "filter" | "sort" | "reply"; readonly at: number } | undefined;
  /** Called once the asked-for control has the focus, so the request isn't met again. */
  readonly onFocused?: () => void;
  /** Whether the panel shows its own title, counts and Close; false in a sheet that has them. */
  readonly headed?: boolean;
  /** Goes to a thread's comment: selects it and scrolls the page to it. */
  readonly onGo: (id: string) => void;
  readonly actions: CommentThreadActions;
  /** The threads ticked for a bulk action. */
  readonly selected: ReadonlySet<string>;
  /** Ticks or unticks the threads `ids`. */
  readonly onSelect: (ids: readonly string[], on: boolean) => void;
  /** Sets the status of the ticked threads `ids`. */
  readonly onSetStatus: (ids: readonly string[], status: StatusChoice) => void;
  /** Deletes the ticked threads `ids`, each with its replies, once the question is answered. */
  readonly onDelete: (ids: readonly string[]) => void;
  /** Whether some thread's parent is missing or its replies loop: the notice shows. */
  readonly broken: boolean;
  /** Closes the panel. */
  readonly onClose: () => void;
  /** The More menu's items (C06, C07): export, import, flatten, the summary. None: no menu. */
  readonly more?: readonly MenuEntry<string>[];
  /** Runs the More menu's item `id`. */
  readonly onMore?: (id: string) => void;
  /** How the menu's shortcut chips are written. */
  readonly keys?: KeyPlatform;
}

/** The More menu: the panel's export, import, flatten and summary commands, each disabled with its reason. */
function MoreMenu({ props }: { props: CommentsPanelProps }): ReactNode {
  const { more, onMore, keys } = props;
  if (more === undefined || onMore === undefined || keys === undefined) return null;
  return (
    <MenuTrigger>
      <IconButton icon="more" label={laterMessage("comments.more.label")} />
      <Menu
        aria-label={laterMessage("comments.more")}
        items={more}
        onAction={onMore}
        platform={keys}
        placement="bottom end"
      />
    </MenuTrigger>
  );
}

/** Each status's icon in the Status menu. */
const STATUS_ICON: Readonly<Record<StatusChoice, IconName>> = {
  none: "clear",
  accepted: "check",
  rejected: "close",
  cancelled: "reset",
  done: "positive",
};

/** The Filter menu: checkbox items with counts, by section; choosing toggles one. */
function FilterMenu({ filters, onFilter }: Pick<CommentsPanelProps, "filters" | "onFilter">): ReactNode {
  const on = filters.flatMap((s) => s.options.filter((o) => o.on).map((o) => `${s.id}:${o.id}`));
  return (
    <MenuTrigger>
      <AriaButton className="paper-button" data-variant="secondary" data-size="32">
        <Icon name="filter" size={16} />
        {on.length === 0
          ? laterMessage("comments.filter")
          : laterMessage("comments.filter.active", { count: on.length })}
        <Icon name="chevron-down" size={16} />
      </AriaButton>
      <AriaPopover className="paper-popover paper-menu-popover" placement="bottom start" style={POPOVER_LAYER}>
        <AriaMenu
          className="paper-menu"
          aria-label={laterMessage("comments.filter")}
          selectionMode="multiple"
          selectedKeys={on}
          onAction={(key) => {
            const [section = "", option = ""] = String(key).split(/:(.*)/s);
            const now = on.includes(String(key));
            onFilter(section, option, !now);
          }}
        >
          {filters.map((section) => (
            <MenuSection key={section.id} id={section.id}>
              <Header className="paper-menu-reason">{section.label}</Header>
              {section.options.map((o) => (
                <MenuItem key={o.id} id={`${section.id}:${o.id}`} textValue={o.label} className="paper-menu-item">
                  {({ isSelected }) => (
                    <>
                      {/* The icon column holds the tick of a filter that is on, as a menu's icons hold their place. */}
                      {isSelected ? <Icon name="check" /> : <span className="paper-menu-icon" />}
                      <Text slot="label" className="paper-menu-label">
                        {o.label}
                      </Text>
                      <span className="paper-comments-filter-count">{o.count}</span>
                    </>
                  )}
                </MenuItem>
              ))}
            </MenuSection>
          ))}
        </AriaMenu>
      </AriaPopover>
    </MenuTrigger>
  );
}

/** The filters on, as removable chips, with Clear. */
function FilterChips({ filters, onFilter, onClearFilters }: CommentsPanelProps): ReactNode {
  const on = filters.flatMap((s) => s.options.filter((o) => o.on).map((o) => ({ section: s.id, option: o })));
  if (on.length === 0) return null;
  return (
    <div className="paper-comments-chips">
      {on.map(({ section, option }) => (
        <AriaButton
          key={`${section}:${option.id}`}
          className="paper-comments-chip"
          aria-label={laterMessage("comments.filter.remove", { filter: option.label })}
          onPress={() => onFilter(section, option.id, false)}
        >
          {option.label}
          <Icon name="close" size={16} />
        </AriaButton>
      ))}
      <Button variant="ghost" size={32} onPress={onClearFilters}>
        {laterMessage("comments.filter.clear")}
      </Button>
    </div>
  );
}

/** One thread in the list: a tick, the header that goes to it, and its body, open or not. */
function ThreadEntry({ thread, props }: { thread: CommentThreadItem; props: CommentsPanelProps }): ReactNode {
  const open = props.expanded === thread.id;
  return (
    <li className="paper-comment-thread" data-open={open || undefined}>
      <div className="paper-comment-thread-head">
        <Checkbox
          className="paper-comment-thread-tick"
          aria-label={laterMessage("comments.select", {
            thread: [thread.kindLabel, thread.author].filter((p) => p !== undefined).join(", "),
          })}
          isSelected={props.selected.has(thread.id)}
          onChange={(on) => props.onSelect([thread.id], on)}
        />
        <AriaButton className="paper-comment-thread-go" onPress={() => props.onGo(thread.id)}>
          <CommentThreadHeading thread={thread} />
        </AriaButton>
      </div>
      <div className="paper-comment-thread-body">
        <CommentThreadSummary thread={thread} />
        {open ? (
          <CommentThreadDetail thread={thread} actions={props.actions} />
        ) : (
          <ReplyCount count={thread.replies.length} />
        )}
      </div>
    </li>
  );
}

/** The footer while threads are ticked: how many, Set status and Delete n…. */
function BulkBar({ ids, props }: { ids: readonly string[]; props: CommentsPanelProps }): ReactNode {
  const [asking, setAsking] = useState(false);
  if (ids.length === 0) return null;
  const count = ids.length;
  return (
    <section className="paper-comments-bulk" aria-label={laterMessage("comments.selected", { count })}>
      <span className="paper-comments-bulk-count">
        {laterCountMessage(count, { one: "comments.selected.one", many: "comments.selected" })}
      </span>
      <MenuTrigger>
        <AriaButton className="paper-button" data-variant="secondary" data-size="32">
          {laterMessage("comments.selected.status")}
          <Icon name="chevron-down" size={16} />
        </AriaButton>
        <AriaPopover className="paper-popover paper-menu-popover" placement="top start" style={POPOVER_LAYER}>
          <AriaMenu
            className="paper-menu"
            aria-label={laterMessage("comments.selected.status")}
            onAction={(key) => props.onSetStatus(ids, key as StatusChoice)}
          >
            {STATUS_CHOICES.map((s) => (
              <MenuItem key={s} id={s} textValue={laterMessage(`comments.status.${s}`)} className="paper-menu-item">
                <Icon name={STATUS_ICON[s]} />
                <Text slot="label" className="paper-menu-label">
                  {laterMessage(`comments.status.${s}`)}
                </Text>
              </MenuItem>
            ))}
          </AriaMenu>
        </AriaPopover>
      </MenuTrigger>
      <Button variant="danger" size={32} onPress={() => setAsking(true)}>
        {laterMessage("comments.delete", { count })}
      </Button>
      <QuestionDialog
        open={asking}
        title={laterCountMessage(count, { one: "comments.delete.title.one", many: "comments.delete.title" })}
        description={laterMessage("comments.delete.description")}
        no={laterMessage("comments.delete.no")}
        yes={laterMessage("comments.delete.yes", { count })}
        yesVariant="danger-filled"
        onAnswer={(yes) => {
          setAsking(false);
          if (yes) props.onDelete(ids);
        }}
      />
    </section>
  );
}

/**
 * Meets `props.focus` once its control is drawn (the threads may still be loading when it comes),
 * then says so; the panel's element, which the controls are looked for in.
 */
function usePanelFocus({ focus, onFocused }: CommentsPanelProps) {
  const root = useRef<HTMLElement | null>(null);
  // The request met last, so one is met once even where no `onFocused` clears it.
  const met = useRef<typeof focus>(undefined);
  useEffect(() => {
    if (focus === undefined || focus === met.current) return;
    // The control marked `data-focus`, or the first field or button inside it.
    const at = root.current?.querySelector<HTMLElement>(`[data-focus="${focus.target}"]`);
    const control = at?.matches("input, textarea, select, button")
      ? at
      : at?.querySelector<HTMLElement>("input, textarea, select, button");
    if (control === null || control === undefined) return;
    control.focus();
    met.current = focus;
    onFocused?.();
  });
  return root;
}

/** Placeholder cards while the threads are read: an author line and two lines of text each. */
const SKELETON_CARDS = ["a", "b", "c"] as const;

/** The list's placeholder cards. */
function CommentSkeletons(): ReactNode {
  return (
    <Skeletons className="paper-comments-skeletons">
      {SKELETON_CARDS.map((id) => (
        <span key={id} className="paper-comments-skeleton">
          <Skeleton inlineSize="40%" />
          <Skeleton />
          <Skeleton inlineSize="70%" />
        </span>
      ))}
    </Skeletons>
  );
}

/** The header's count: none while the threads load, how many a filter shows, or how many there are. */
function countLine(props: CommentsPanelProps, filtered: boolean, shown: number): string | null {
  if (props.loading) return null;
  if (filtered) return laterMessage("comments.shown", { shown, count: props.total });
  return laterCountMessage(props.total, { one: "comments.count.one", many: "comments.count" }, { open: props.open });
}

/** The Comments panel (C04). */
export function CommentsPanel(props: CommentsPanelProps): ReactNode {
  const { total, groups, loading = false } = props;
  const shown = groups.flatMap((g) => g.threads);
  // Shown comments that the counts include. "Select all shown" ticks only these; a hidden one is ticked by hand.
  const counted = shown.filter((t) => t.hidden !== true);
  // A file whose comments are all hidden counts none, yet has threads to list.
  const empty = total + (props.hiddenCount ?? 0) === 0;
  const filtered = props.query.trim() !== "" || props.filters.some((s) => s.options.some((o) => o.on));
  const ticked = shown.filter((t) => props.selected.has(t.id)).map((t) => t.id);
  const all = counted.length > 0 && counted.every((t) => props.selected.has(t.id));
  const root = usePanelFocus(props);
  const titleId = useId();
  return (
    <section ref={root} className="paper-comments" aria-labelledby={titleId}>
      <header className="paper-comments-header" data-headed={props.headed === false ? undefined : ""}>
        <div>
          <h2 id={titleId} className="paper-comments-title" hidden={props.headed === false}>
            {laterMessage("comments.title")}
          </h2>
          <p className="paper-comments-count" aria-live="polite">
            {countLine(props, filtered, counted.length)}
          </p>
          <LoadingStatus loading={loading} label={laterMessage("comments.loading")} />
        </div>
        <div className="paper-comments-header-buttons">
          <MoreMenu props={props} />
          {props.headed === false ? null : (
            <IconButton icon="close" label={laterMessage("comments.close")} onPress={props.onClose} />
          )}
        </div>
      </header>
      {loading ? (
        <CommentSkeletons />
      ) : empty ? (
        <EmptyState title={laterMessage("comments.empty.title")} headingLevel={3}>
          {laterMessage("comments.empty.body")}
        </EmptyState>
      ) : (
        <>
          <div className="paper-comments-tools">
            <div data-focus="search">
              <TextInput label={laterMessage("comments.search")} value={props.query} onChange={props.onQuery} />
            </div>
            <div className="paper-comments-tools-row">
              <span data-focus="filter">
                <FilterMenu filters={props.filters} onFilter={props.onFilter} />
              </span>
              <span data-focus="sort">
                <Select
                  label={laterMessage("comments.sort")}
                  options={COMMENT_SORTS.map((s) => ({
                    value: s,
                    label: laterMessage(`comments.sort.${s}`),
                  }))}
                  value={props.sort}
                  onChange={props.onSort}
                />
              </span>
            </div>
            <FilterChips {...props} />
          </div>
          {props.broken ? (
            <Notice tone="neutral" title={laterMessage("comments.broken.title")}>
              {laterMessage("comments.broken")}
            </Notice>
          ) : null}
          {shown.length === 0 ? (
            <EmptyState
              title={laterMessage("comments.none.title")}
              headingLevel={3}
              actions={
                <Button variant="ghost" onPress={props.onClearFilters}>
                  {laterMessage("comments.filter.clear")}
                </Button>
              }
            />
          ) : (
            <>
              <Checkbox
                isSelected={all}
                isIndeterminate={ticked.length > 0 && !all}
                isDisabled={counted.length === 0}
                onChange={(on) =>
                  // Unticking clears every row shown, the ones ticked by hand too.
                  props.onSelect(
                    (on ? counted : shown).map((t) => t.id),
                    on,
                  )
                }
              >
                {laterMessage("comments.select.all")}
              </Checkbox>
              <fieldset className="paper-comments-list" aria-label={laterMessage("comments.threads")}>
                {groups.map((g, i) => (
                  <div key={g.title ?? i} className="paper-comments-page">
                    {g.title === undefined ? null : <h3 className="paper-comments-page-title">{g.title}</h3>}
                    <ul className="paper-comments-threads" aria-label={g.title ?? laterMessage("comments.threads")}>
                      {g.threads.map((t) => (
                        <ThreadEntry key={t.id} thread={t} props={props} />
                      ))}
                    </ul>
                  </div>
                ))}
              </fieldset>
            </>
          )}
          <BulkBar ids={ticked} props={props} />
        </>
      )}
    </section>
  );
}
