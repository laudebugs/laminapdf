// Redact mode's states (Paper G08), for the axe and size tests and the gallery: the toolbar with a
// tool on and with the preview on, the Review tab empty and with marks in each state (an area over
// text, a mark on a signature, a page whose scan may not line up), and the mark's inspector.

import type { ReactElement } from "react";
import { RedactInspector, RedactReviewPanel, type RedactRow, RedactToolbar } from "../src/editing.ts";
import { WithCommands } from "./commands.tsx";
import { FakeEdits } from "./fakes.ts";

/** One state of a component (states.tsx's `Example`). */
interface RedactExample {
  component: string;
  state: string;
  element: () => ReactElement;
}

const noop = () => {};

/** The handlers Redact's toolbar needs to show its tools. */
const ACTIONS = Object.fromEntries(
  ["redact.mark-text", "redact.mark-area", "redact.preview", "redact.done"].map((id) => [id, noop]),
);

const ROWS: RedactRow[] = [
  {
    id: "a1",
    page: 1,
    text: "R. Osei, case lead",
    kind: "text",
    review: "accepted",
    snapped: 0,
    touchesSignature: false,
    ocr: false,
    unreadable: false,
    unpreviewable: false,
  },
  {
    id: "a2",
    page: 22,
    text: "4111 1111 1111 1111",
    kind: "area",
    review: "toReview",
    snapped: 1,
    touchesSignature: false,
    ocr: true,
    unreadable: false,
    unpreviewable: false,
  },
  {
    id: "a3",
    page: 22,
    text: "",
    kind: "area",
    review: "toReview",
    snapped: 0,
    touchesSignature: true,
    ocr: false,
    unreadable: false,
    unpreviewable: false,
  },
  {
    id: "a4",
    page: 22,
    text: "East region",
    kind: "text",
    review: "rejected",
    snapped: 0,
    touchesSignature: false,
    ocr: false,
    unreadable: false,
    unpreviewable: false,
  },
];

const pageName = (index: number) => String(index + 1);

const toolbar = (tool: "select" | "text" | "area", preview: boolean, hint: string) => (
  <WithCommands edits={new FakeEdits()} redact actions={ACTIONS}>
    <RedactToolbar tool={tool} preview={preview} count={4} hint={hint} />
  </WithCommands>
);

/** Redact's toolbar, Review tab and inspector, in each state. */
export const redactExamples: RedactExample[] = [
  {
    component: "RedactToolbar",
    state: "Mark text on, 4 marks",
    element: () => toolbar("text", false, "Drag across text to mark it, or select text and press Enter."),
  },
  {
    component: "RedactToolbar",
    state: "previewing",
    element: () => toolbar("select", true, "Previewing: the page can’t be changed until you turn Preview result off."),
  },
  {
    component: "RedactReviewPanel",
    state: "nothing marked yet",
    element: () => (
      <RedactReviewPanel
        rows={[]}
        selected={undefined}
        pageName={pageName}
        onSelect={noop}
        onReview={noop}
        onAcceptAll={noop}
        onNext={noop}
      />
    ),
  },
  {
    component: "RedactReviewPanel",
    state: "marks in each state, one selected",
    element: () => (
      <RedactReviewPanel
        rows={ROWS}
        selected="a2"
        pageName={pageName}
        onSelect={noop}
        onReview={noop}
        onAcceptAll={noop}
        onNext={noop}
      />
    ),
  },
  {
    component: "RedactInspector",
    state: "a text mark to review",
    element: () => (
      <RedactInspector
        row={ROWS[1] as RedactRow}
        context="Page 23"
        overlayText=""
        fill="black"
        onOverlayText={noop}
        onFill={noop}
        onReview={noop}
        onDelete={noop}
      />
    ),
  },
  {
    component: "RedactInspector",
    state: "locked while previewing",
    element: () => (
      <RedactInspector
        row={ROWS[0] as RedactRow}
        context="Page 2"
        overlayText="Redacted"
        fill="white"
        locked="Previewing: the page can’t be changed until you turn Preview result off."
        onOverlayText={noop}
        onFill={noop}
        onReview={noop}
        onDelete={noop}
      />
    ),
  },
];
