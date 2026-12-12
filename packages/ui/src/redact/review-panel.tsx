// The Review tab while Redact mode is on (Paper G08): "Marked for redaction", the counts ("2
// accepted · 1 to review · 0 rejected"), Accept all and Next to review, then the marks grouped by
// page. Each row names the marked text, or says it is an area, with its kind and state in words, and
// Accept and Reject toggles whose names include the text. A rejected row is struck through. Under a
// row: why an area over text draws fixed-width boxes, a mark that touches a signature, and a page
// whose scan text may not line up. The rows are a list the arrow keys move through; Enter (or a
// click) selects the mark on the page. Nothing here says "redacted": nothing is removed yet.

import { type KeyboardEvent, type ReactNode, useRef } from "react";
import { Button } from "../components/button.js";
import { EmptyState } from "../components/empty-state.js";
import { keyTarget } from "../components/list-keys.js";
import { ToggleButton } from "../components/toggle.js";
import { laterMessage } from "../later-messages.js";

/** A mark's review state. */
export type RedactReview = "toReview" | "accepted" | "rejected";

/** One row of the review list. */
export interface RedactRow {
  /** The mark's annotation ID. */
  readonly id: string;
  /** Its page, from 0. */
  readonly page: number;
  /** The text under it now; empty for an area over no text. */
  readonly text: string;
  readonly kind: "text" | "area";
  readonly review: RedactReview;
  /** An area over text: applying draws each line of it as a fixed-width box (how many). */
  readonly snapped: number;
  readonly touchesSignature: boolean;
  /** The page has scan text that may not line up with this area. */
  readonly ocr: boolean;
  /** The page has text the selection couldn't read (a font missing or unreadable). */
  readonly unreadable: boolean;
  /** The page can't be previewed. */
  readonly unpreviewable: boolean;
}

/** Props of `RedactReviewPanel`. */
export interface RedactReviewPanelProps {
  readonly rows: readonly RedactRow[];
  /** The selected mark's ID. */
  readonly selected: string | undefined;
  /** Page `index`'s name as the page indicator shows it. */
  readonly pageName: (index: number) => string;
  /** Why the marks can't be changed, when they can't (the file's permissions, a blocked session). */
  readonly locked?: string;
  /** A row was chosen (a click, or Enter): its mark is selected on the page. */
  readonly onSelect: (row: RedactRow) => void;
  /** Sets a row's state: pressing a pressed Accept or Reject takes it back to review. */
  readonly onReview: (row: RedactRow, state: RedactReview) => void;
  /** Accept all: accepts every mark to review. */
  readonly onAcceptAll: () => void;
  /** Next to review: selects the next mark to review. */
  readonly onNext: () => void;
}

/** How a row names its mark: the words applying takes, in quotes, or its kind when it takes none. */
export function rowName(row: Pick<RedactRow, "text" | "kind">): string {
  return row.text === "" ? laterMessage(`redact.kind.${row.kind}`) : laterMessage("redact.quoted", { text: row.text });
}

/** "Text · to review", "Area · over text · accepted". */
function rowKind(row: RedactRow): string {
  return [
    laterMessage(`redact.kind.${row.kind}`),
    ...(row.kind === "area" && row.snapped > 0 ? [laterMessage("redact.kind.overText")] : []),
    laterMessage(`redact.state.${row.review}`),
  ].join(" · ");
}

/** What a row warns of, each a line under it. */
function rowNotes(row: RedactRow): string[] {
  return [
    ...(row.kind === "area" && row.snapped > 0 ? [laterMessage("redact.snapped")] : []),
    ...(row.touchesSignature ? [laterMessage("redact.signature")] : []),
    ...(row.ocr ? [laterMessage("redact.ocr")] : []),
    ...(row.unreadable ? [laterMessage("redact.unreadable")] : []),
    ...(row.unpreviewable ? [laterMessage("redact.unpreviewable.row")] : []),
  ];
}

/** One row: its name and kind (the button that selects it), Accept and Reject, then its notes. */
function Row(props: {
  readonly row: RedactRow;
  readonly selected: boolean;
  readonly focusable: boolean;
  readonly locked: boolean;
  readonly onSelect: () => void;
  readonly onReview: (state: RedactReview) => void;
  readonly onKey: (event: KeyboardEvent) => void;
}): ReactNode {
  const { row } = props;
  const name = rowName(row);
  const toggle = (state: "accepted" | "rejected") => (on: boolean) => props.onReview(on ? state : "toReview");
  return (
    <li
      className="paper-redact-row"
      data-review={row.review}
      data-selected={props.selected || undefined}
      data-mark={row.id}
    >
      <button
        type="button"
        className="paper-redact-row-main"
        aria-current={props.selected || undefined}
        tabIndex={props.focusable ? 0 : -1}
        onClick={props.onSelect}
        onKeyDown={props.onKey}
      >
        <span className="paper-redact-row-text">{name}</span>
        <span className="paper-redact-row-kind">{rowKind(row)}</span>
      </button>
      <div className="paper-redact-row-actions">
        <ToggleButton
          icon="check"
          isSelected={row.review === "accepted"}
          isDisabled={props.locked}
          aria-label={laterMessage("redact.accept.named", { name })}
          onChange={toggle("accepted")}
        >
          {laterMessage("redact.accept")}
        </ToggleButton>
        <ToggleButton
          icon="close"
          isSelected={row.review === "rejected"}
          isDisabled={props.locked}
          aria-label={laterMessage("redact.reject.named", { name })}
          onChange={toggle("rejected")}
        >
          {laterMessage("redact.reject")}
        </ToggleButton>
      </div>
      {rowNotes(row).map((note) => (
        <p key={note} className="paper-redact-row-note">
          {note}
        </p>
      ))}
    </li>
  );
}

/** The counts line: "2 accepted · 1 to review · 0 rejected". */
function countsOf(rows: readonly RedactRow[]): string {
  const count = (review: RedactReview) => rows.filter((r) => r.review === review).length;
  return laterMessage("redact.counts", {
    accepted: count("accepted"),
    toReview: count("toReview"),
    rejected: count("rejected"),
  });
}

/** The Review tab's panel. */
export function RedactReviewPanel(props: RedactReviewPanelProps): ReactNode {
  const { rows, selected, pageName } = props;
  const list = useRef<HTMLDivElement>(null);
  if (rows.length === 0) {
    return (
      <div className="paper-redact-review">
        <EmptyState title={laterMessage("redact.empty.title")} headingLevel={3}>
          {laterMessage("redact.empty.text")}
        </EmptyState>
      </div>
    );
  }
  const at = Math.max(
    0,
    rows.findIndex((r) => r.id === selected),
  );
  const key = (index: number) => (event: KeyboardEvent) => {
    const to = keyTarget(event.key, index, rows.length);
    const row = to === undefined ? undefined : rows[to];
    if (row === undefined) return;
    event.preventDefault();
    list.current?.querySelector<HTMLElement>(`[data-mark="${CSS.escape(row.id)}"] .paper-redact-row-main`)?.focus();
  };
  const pages = [...new Set(rows.map((r) => r.page))];
  const locked = props.locked !== undefined;
  const toReview = rows.some((r) => r.review === "toReview");
  return (
    <div className="paper-redact-review" ref={list}>
      <h3 className="paper-redact-review-title">{laterMessage("redact.review.title")}</h3>
      <p className="paper-redact-review-counts">{countsOf(rows)}</p>
      <div className="paper-redact-review-actions">
        <Button size={30} isDisabled={locked || !toReview} onPress={props.onAcceptAll}>
          {laterMessage("redact.acceptAll")}
        </Button>
        <Button size={30} variant="ghost" isDisabled={!toReview} onPress={props.onNext}>
          {laterMessage("redact.nextToReview")}
        </Button>
      </div>
      {props.locked === undefined ? null : <p className="paper-redact-review-locked">{props.locked}</p>}
      {pages.map((page) => (
        <div key={page} className="paper-redact-page">
          <h4 className="paper-redact-page-title">{laterMessage("redact.page", { page: pageName(page) })}</h4>
          <ul className="paper-redact-rows">
            {rows.map((row, index) =>
              row.page !== page ? null : (
                <Row
                  key={row.id}
                  row={row}
                  selected={row.id === selected}
                  focusable={index === at}
                  locked={locked}
                  onSelect={() => props.onSelect(row)}
                  onReview={(state) => props.onReview(row, state)}
                  onKey={key(index)}
                />
              ),
            )}
          </ul>
        </div>
      ))}
    </div>
  );
}
