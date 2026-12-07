// The review of suggested fields (Paper P07): the Fields tab's suggestions view and the inspector
// of the suggestion chosen. A row names the suggestion and its type, with Accept and Reject; an
// accepted or rejected row says so in a badge, and a rejected one can be restored. ↑ and ↓ move
// along the rows, Enter accepts and Delete rejects. The app holds the review; this draws it.

import { type KeyboardEvent, type ReactNode, useRef } from "react";
import { Badge } from "../components/badge.js";
import { Button, IconButton } from "../components/button.js";
import { EmptyState } from "../components/empty-state.js";
import { Select } from "../components/field.js";
import { keyTarget } from "../components/list-keys.js";
import { ProgressBar } from "../components/progress.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import { QuestionDialog } from "../overlays/question-dialog.js";
import { CommittedText } from "./committed-text.js";
import { DATE_PATTERNS } from "./design-behaviour.js";

/** The field types a suggestion can become. */
export type SuggestionKind = "text" | "date" | "check" | "radio" | "dropdown" | "signature";

/** Every type the inspector's Field type offers, in its order. */
const KINDS: readonly SuggestionKind[] = ["text", "date", "check", "radio", "dropdown", "signature"];

/** One row of the suggestions view. */
export interface SuggestionRow {
  readonly id: string;
  /** The 0-based page it is on. */
  readonly page: number;
  /** What the row says: the label it was found beside, else the name it gets. */
  readonly title: string;
  readonly kind: SuggestionKind;
  /** How many boxes it has: a radio group's options. */
  readonly boxes: number;
  /** A tall text field takes several lines. */
  readonly multiline: boolean;
  readonly status: "pending" | "accepted" | "rejected";
}

/** The type tag of `row`, as the page and the rows show it: "Date", "Radio group · 3". */
export function suggestionTag(row: Pick<SuggestionRow, "kind" | "boxes" | "multiline">): string {
  if (row.kind === "radio") return laterMessage("form.suggest.tag.radio", { count: row.boxes });
  if (row.kind === "text" && row.multiline) return laterMessage("form.suggest.tag.textLines");
  return laterMessage(`form.suggest.tag.${row.kind}`);
}

/** What a grouping hint says of the check boxes `titles`: the first two by name, then how many more. */
function hintText(titles: readonly string[]): string {
  const [first = "", second = ""] = titles;
  return titles.length > 2
    ? laterMessage("form.suggest.hintMore", { first, second, more: titles.length - 2 })
    : laterMessage("form.suggest.hint", { first, second });
}

/** Props of `SuggestionsPanel`. */
export interface SuggestionsPanelProps {
  readonly rows: readonly SuggestionRow[];
  /** Detection is running on this many pages; undefined once it is done. */
  readonly running: number | undefined;
  /** The suggestion the inspector shows. */
  readonly current: string | undefined;
  /** The suggestions chosen, for Group as one radio group. */
  readonly chosen: ReadonlySet<string>;
  /** Runs of check boxes that look like one choice, each as its rows' titles and IDs. */
  readonly hints: readonly { readonly ids: readonly string[]; readonly titles: readonly string[] }[];
  /** Page `index`'s name as the page indicator shows it. */
  readonly pageName: (index: number) => string;
  /** A row was chosen; `add` when Shift or Ctrl was held. */
  readonly onSelect: (id: string, add: boolean) => void;
  /** A row's Accept, or Enter on the row. */
  readonly onAccept: (id: string) => void;
  /** A row's Reject, or Delete on the row. */
  readonly onReject: (id: string) => void;
  /** A rejected row's Restore. */
  readonly onRestore: (id: string) => void;
  /** A hint's Group as one radio group, with the IDs of its check boxes. */
  readonly onGroup: (ids: readonly string[]) => void;
}

/** The Fields tab while suggestions are reviewed. */
export function SuggestionsPanel(props: SuggestionsPanelProps): ReactNode {
  const { rows } = props;
  const list = useRef<HTMLUListElement>(null);
  if (props.running !== undefined) {
    return (
      <div className="paper-design-suggest-empty">
        <ProgressBar label={laterMessage("form.suggest.running", { count: props.running })} />
      </div>
    );
  }
  if (rows.length === 0) {
    return (
      <EmptyState title={laterMessage("form.suggest.none")} headingLevel={3}>
        {laterMessage("form.suggest.noneHelp")}
      </EmptyState>
    );
  }
  const keys = (event: KeyboardEvent, at: number) => {
    const row = rows[at];
    if (row === undefined) return;
    if (event.key === "Enter" && row.status === "pending") {
      event.preventDefault();
      props.onAccept(row.id);
      return;
    }
    if ((event.key === "Delete" || event.key === "Backspace") && row.status === "pending") {
      event.preventDefault();
      props.onReject(row.id);
      return;
    }
    const to = keyTarget(event.key, at, rows.length);
    const next = to === undefined ? undefined : rows[to];
    if (next === undefined) return;
    event.preventDefault();
    props.onSelect(next.id, false);
    list.current?.querySelector<HTMLElement>(`[data-suggestion-row="${CSS.escape(next.id)}"]`)?.focus();
  };
  const focusAt = Math.max(
    0,
    rows.findIndex((r) => r.id === props.current),
  );
  return (
    <div className="paper-design-suggest">
      {props.hints.map((hint) => (
        <div key={hint.ids.join(" ")} className="paper-design-suggest-hint">
          <p>{hintText(hint.titles)}</p>
          <Button size={30} icon="radio-group" onPress={() => props.onGroup(hint.ids)}>
            {laterMessage("form.suggest.group")}
          </Button>
        </div>
      ))}
      <ul ref={list} className="paper-design-suggest-rows" aria-label={laterMessage("form.suggest.list")}>
        {rows.map((row, i) => (
          <li key={row.id} className="paper-design-suggest-row" data-status={row.status}>
            <button
              type="button"
              className="paper-design-suggest-pick"
              data-suggestion-row={row.id}
              data-chosen={props.chosen.has(row.id) ? "true" : "false"}
              aria-current={row.id === props.current ? "true" : undefined}
              tabIndex={i === focusAt ? 0 : -1}
              title={laterMessage("form.design.fields.page", { page: props.pageName(row.page) })}
              onClick={(event) => props.onSelect(row.id, event.shiftKey || event.ctrlKey || event.metaKey)}
              onKeyDown={(event) => keys(event, i)}
            >
              <span className="paper-design-row-name">{row.title}</span>
              <span className="paper-design-row-type">{suggestionTag(row)}</span>
            </button>
            <RowActions row={row} props={props} />
          </li>
        ))}
      </ul>
    </div>
  );
}

/** A row's Accept and Reject, or its badge with Restore once it is rejected. */
function RowActions({ row, props }: { row: SuggestionRow; props: SuggestionsPanelProps }): ReactNode {
  if (row.status === "accepted") return <Badge tone="positive">{laterMessage("form.suggest.accepted")}</Badge>;
  if (row.status === "rejected") {
    return (
      <>
        <Badge>{laterMessage("form.suggest.rejected")}</Badge>
        <Button size={26} onPress={() => props.onRestore(row.id)}>
          {laterMessage("form.suggest.restore")}
        </Button>
      </>
    );
  }
  return (
    <>
      <IconButton
        size={26}
        icon="check"
        label={laterMessage("form.suggest.acceptRow", { title: row.title })}
        excludeFromTabOrder
        onPress={() => props.onAccept(row.id)}
      />
      <IconButton
        size={26}
        icon="close"
        label={laterMessage("form.suggest.rejectRow", { title: row.title })}
        excludeFromTabOrder
        onPress={() => props.onReject(row.id)}
      />
    </>
  );
}

/** The suggestion the inspector shows. */
export interface SuggestionView extends SuggestionRow {
  /** Its place among the page's suggestions, from 1, and how many the page has. */
  readonly index: number;
  readonly count: number;
  /** Why lamina suggests it, in words. */
  readonly reason: string;
  /** The name the field gets, and its accessible label. */
  readonly name: string;
  readonly tooltip: string;
  /** A date field's pattern. */
  readonly pattern: string;
}

/** Props of `SuggestionInspector`. */
export interface SuggestionInspectorProps {
  readonly suggestion: SuggestionView;
  /** What is wrong with the name last typed. */
  readonly nameError: string | undefined;
  /** A type was chosen in Field type. */
  readonly onKind: (kind: SuggestionKind) => void;
  /** A name was typed and committed. */
  readonly onName: (name: string) => void;
  /** An accessible label was typed and committed. */
  readonly onLabel: (label: string) => void;
  /** A date pattern was chosen in Date format. */
  readonly onPattern: (pattern: string) => void;
  /** Accept: the suggestion becomes a field. */
  readonly onAccept: () => void;
  /** Reject: the suggestion goes from the page. */
  readonly onReject: () => void;
  /** Next: the inspector shows the next suggestion. */
  readonly onNext: () => void;
}

/** The inspector of one suggestion: why it is there, the field it would make, Accept, Reject and Next. */
export function SuggestionInspector(props: SuggestionInspectorProps): ReactNode {
  const s = props.suggestion;
  const pending = s.status === "pending";
  return (
    <div className="paper-comment-inspector paper-content-inspector paper-design-inspector">
      <header className="paper-comment-inspector-head">
        <h2 className="paper-comment-inspector-title">
          {laterMessage("form.suggest.title", { type: laterMessage(`form.suggest.kind.${s.kind}`) })}
        </h2>
        <p className="paper-comment-inspector-context">
          {laterMessage("form.suggest.context", { page: s.page + 1, index: s.index, count: s.count })}
        </p>
      </header>
      <section className="paper-design-suggest-why" aria-label={laterMessage("form.suggest.why")}>
        <h3>{laterMessage("form.suggest.why")}</h3>
        <p>{s.reason}</p>
      </section>
      {pending ? (
        <>
          <Select
            label={laterMessage("form.suggest.type")}
            value={s.kind}
            options={KINDS.map((k) => ({ value: k, label: laterMessage(`form.suggest.typeName.${k}`) }))}
            onChange={(kind) => props.onKind(kind as SuggestionKind)}
          />
          <CommittedText
            label={laterMessage("form.design.name")}
            value={s.name}
            description={laterMessage("form.design.nameHelp")}
            errorMessage={props.nameError}
            onCommit={props.onName}
          />
          <CommittedText
            label={laterMessage("form.design.label")}
            value={s.tooltip}
            description={laterMessage("form.suggest.labelHelp")}
            onCommit={props.onLabel}
          />
          {s.kind === "date" ? (
            <Select
              label={laterMessage("form.suggest.dateFormat")}
              value={s.pattern}
              options={DATE_PATTERNS.map((p) => ({ value: p, label: p }))}
              onChange={props.onPattern}
            />
          ) : null}
        </>
      ) : (
        <Badge tone={s.status === "accepted" ? "positive" : "neutral"}>
          {laterMessage(s.status === "accepted" ? "form.suggest.accepted" : "form.suggest.rejected")}
        </Badge>
      )}
      <div className="paper-comment-inspector-actions">
        {pending ? (
          <>
            <Button size={30} variant="primary" icon="check" onPress={props.onAccept}>
              {laterMessage("form.suggest.accept")}
            </Button>
            <Button size={30} icon="close" onPress={props.onReject}>
              {laterMessage("form.suggest.reject")}
            </Button>
          </>
        ) : null}
        <Button size={30} onPress={props.onNext}>
          {laterMessage("form.suggest.next")}
        </Button>
      </div>
    </div>
  );
}

/** Props of `SuggestionsLeaveDialog`. */
export interface SuggestionsLeaveDialogProps {
  /** How many suggestions aren't reviewed, while leaving waits for an answer; undefined otherwise. */
  readonly pending: number | undefined;
  /** Leave them (`true`), or keep reviewing. */
  readonly onAnswer: (leave: boolean) => void;
}

/** What leaving Form design asks while suggestions aren't reviewed: "7 suggestions not reviewed. Leave them?" */
export function SuggestionsLeaveDialog({ pending, onAnswer }: SuggestionsLeaveDialogProps): ReactNode {
  return (
    <QuestionDialog
      open={pending !== undefined}
      title={laterCountMessage(pending ?? 0, {
        one: "form.suggest.leaveTitle.one",
        many: "form.suggest.leaveTitle.many",
      })}
      description={laterMessage("form.suggest.leave")}
      no={laterMessage("form.suggest.leaveNo")}
      yes={laterMessage("form.suggest.leaveYes")}
      yesVariant="primary"
      onAnswer={onAnswer}
    />
  );
}
