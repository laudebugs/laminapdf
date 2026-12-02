// The Sanitise dialog's and report's states (Paper G07), for the axe and size tests and the
// gallery: looking through the file, what it found (with a signed file's notice and a dynamic XFA
// form's warning), nothing found, and the report docked after a removal.

import type { ReactElement } from "react";
import { SanitiseDialog, type SanitiseReportData, SanitiseReportPanel, type SanitiseState } from "../src/editing.ts";

/** One state of a component (states.tsx's `Example`). */
interface SanitiseExample {
  component: string;
  state: string;
  element: () => ReactElement;
}

const noop = () => {};
const NONE = new Map<never, string>();

const FOUND: SanitiseReportData = {
  schema: "laminapdf.sanitise/1",
  categories: ["history", "metadata", "attachments", "active-content", "annotations", "hidden-content"],
  kept: [],
  metadata: [
    { kind: "info", object: 60 },
    { kind: "xmp", object: 50 },
    { kind: "thumbnail", object: 6, holder: 4 },
  ],
  annotations: [{ kind: "annotation", object: 10, index: 0, subtype: "Text" }],
  attachments: [{ kind: "embedded-file", object: 21 }],
  activeContent: [{ kind: "trigger", object: 30, subtype: "JavaScript", trigger: "OpenAction" }, { kind: "xfa" }],
  hiddenContent: [{ kind: "optional-content-group", object: 70 }],
  hiddenKept: [{ kind: "invisible-text", object: 3, index: 0, count: 1 }],
  history: [{ kind: "revision", index: 0 }],
  warnings: [{ code: "xfa-only-content-removed" }],
};

const BASE: SanitiseState = {
  dialog: { phase: "scanning" },
  selection: new Set(["metadata", "attachments", "active-content", "hidden-content", "history"]),
  preset: "sharing",
  chosen: undefined,
  busy: false,
  error: undefined,
  report: undefined,
  reportOpen: false,
};

const dialog = (state: Partial<SanitiseState>) => (
  <SanitiseDialog
    state={{ ...BASE, ...state }}
    fileName="Q3-board-report-draft.pdf"
    onPreset={noop}
    onTick={noop}
    onRemove={noop}
    onClose={noop}
  />
);

/** The Sanitise dialog and report, in each state. */
export const sanitiseExamples: SanitiseExample[] = [
  { component: "SanitiseDialog", state: "looking through the file", element: () => dialog({}) },
  {
    component: "SanitiseDialog",
    state: "found, before sharing, a dynamic XFA form",
    element: () =>
      dialog({ dialog: { phase: "ready", preview: FOUND, signatures: 0, unavailable: NONE }, chosen: FOUND }),
  },
  {
    component: "SanitiseDialog",
    state: "a signed file",
    element: () =>
      dialog({ dialog: { phase: "ready", preview: FOUND, signatures: 2, unavailable: NONE }, chosen: FOUND }),
  },
  {
    component: "SanitiseDialog",
    state: "nothing hidden to remove",
    element: () =>
      dialog({
        dialog: {
          phase: "ready",
          preview: {
            ...FOUND,
            metadata: [],
            annotations: [],
            attachments: [],
            activeContent: [],
            hiddenContent: [],
            history: [],
          },
          signatures: 0,
          unavailable: NONE,
        },
      }),
  },
  {
    component: "SanitiseDialog",
    state: "hidden content can't be read",
    element: () =>
      dialog({
        dialog: {
          phase: "ready",
          preview: FOUND,
          signatures: 0,
          unavailable: new Map([["hidden-content", "the part of Lamina PDF that edits page content didn’t load."]]),
        },
        chosen: FOUND,
      }),
  },
  {
    component: "SanitiseDialog",
    state: "nothing it can remove, hidden content it can't",
    element: () => {
      const empty = {
        ...FOUND,
        metadata: [],
        annotations: [],
        attachments: [],
        activeContent: [],
        hiddenContent: [],
        history: [],
        warnings: [],
      };
      return dialog({
        dialog: {
          phase: "ready",
          preview: empty,
          signatures: 0,
          unavailable: new Map([["hidden-content", "this app can’t remove hidden content yet."]]),
        },
        chosen: empty,
      });
    },
  },
  {
    component: "SanitiseDialog",
    state: "the file couldn't be read",
    element: () => dialog({ dialog: { phase: "failed", reason: "a password-protected file can’t be changed yet." } }),
  },
  {
    component: "SanitiseReportPanel",
    state: "after a removal, comments kept",
    element: () => (
      <SanitiseReportPanel
        state={{
          report: { ...FOUND, categories: ["history", "metadata", "attachments"], kept: ["annotations"] },
          preview: FOUND,
          left: 0,
          at: new Date(Date.UTC(2026, 9, 29, 16, 52)),
          signatures: 1,
        }}
        isOpen
        when="29 Oct 2026, 16:52"
        unsaved
        keys="mac"
        onExport={noop}
        onCopy={noop}
        onClose={noop}
      />
    ),
  },
];
