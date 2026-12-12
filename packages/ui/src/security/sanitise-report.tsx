// The Sanitise report (Paper G07): what a sanitise removed, docked beside the page (a sheet at the
// large detent on a phone). A notice with the count and what the scan after the removal found, a
// section per category with each item removed, a Kept section for the categories left alone and
// the hidden content that stayed, then Export report… (JSON or text) and Copy as text. Every item
// is named by its kind, page and object number: the report holds no text of the document.

import { Icon } from "@laminapdf/icons/react";
import { type ReactNode, useMemo } from "react";
import { MenuTrigger } from "react-aria-components";
import { Button } from "../components/button.js";
import { Notice } from "../components/notice.js";
import type { KeyPlatform } from "../components/shortcut-chip.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import { usePhoneLayout } from "../overlays/dialog.js";
import { Menu } from "../overlays/popover.js";
import { BottomSheet } from "../overlays/sheet.js";
import { DockedPanel } from "../reader/docked-panel.js";
import {
  capped,
  categoryName,
  countText,
  itemCount,
  keptCount,
  keptLines,
  moreText,
  removedCount,
  removedSections,
  reportNotes,
  scanSentence,
  shownItems,
} from "./sanitise.js";
import type { SanitiseReportState } from "./sanitise-flow.js";

/** The formats Export report… writes. */
export type SanitiseExportFormat = "json" | "text";

/** Props of `SanitiseReportPanel`. */
export interface SanitiseReportPanelProps {
  readonly state: SanitiseReportState;
  /** Whether it shows. */
  readonly isOpen: boolean;
  /** When the removal was made, in words ("1 Dec 2026, 10:04"). */
  readonly when: string;
  /** Whether the removal is not saved yet. */
  readonly unsaved: boolean;
  /** How shortcut chips are written in the export menu. */
  readonly keys: KeyPlatform;
  /** Export report… chose a format. */
  readonly onExport: (format: SanitiseExportFormat) => void;
  /** Copy as text. */
  readonly onCopy: () => void;
  /** The close button, Escape, or the sheet dismissed. */
  readonly onClose: () => void;
}

/** A list of the report's lines, each with its icon: a tick for removed, a dash for kept. */
function Lines({ shown, more, kept }: { shown: readonly string[]; more: number; kept: boolean }): ReactNode {
  return (
    <ul className="paper-sanitise-report-items">
      {shown.map((line, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the report never changes while it shows
        <li key={i} data-kept={kept || undefined}>
          {kept ? <span className="paper-sanitise-dash" aria-hidden="true" /> : <Icon name="check" size={16} />}
          <span>{line}</span>
        </li>
      ))}
      {more === 0 ? null : (
        <li data-kept>
          <span className="paper-sanitise-dash" aria-hidden="true" />
          <span>{moreText(more)}</span>
        </li>
      )}
    </ul>
  );
}

/** The report's body, the same docked and in the sheet. */
function Body(props: SanitiseReportPanelProps): ReactNode {
  const { report, preview, left } = props.state;
  const removed = removedCount(report);
  const kept = useMemo(() => capped(keptLines(report, preview)), [report, preview]);
  // A report may list hundreds of thousands of items: the panel shows the first few hundred, put
  // in words once, and an export keeps them all.
  const sections = useMemo(
    () => removedSections(report).map((section) => ({ ...section, shown: shownItems(section.items) })),
    [report],
  );
  return (
    <div className="paper-sanitise-report">
      <Notice
        tone={left === 0 ? "positive" : "warning"}
        title={laterCountMessage(removed, { one: "sanitise.removed.one", many: "sanitise.removed" })}
      >
        {scanSentence(left)}
      </Notice>
      {reportNotes(report, props.state.signatures).map((note) => (
        <p key={note} className="paper-sanitise-note">
          {note}
        </p>
      ))}
      {sections.map(({ category, items, shown }) => (
        <section key={category} className="paper-sanitise-report-section">
          <h3>
            <span>{categoryName(category)}</span>
            <span className="paper-sanitise-report-count">
              {laterMessage(category === "history" ? "sanitise.removedOnSave" : "sanitise.removedCount", {
                count: countText(items.length),
              })}
            </span>
          </h3>
          <Lines shown={shown.lines} more={shown.more} kept={false} />
        </section>
      ))}
      {kept.shown.length === 0 ? null : (
        <section className="paper-sanitise-report-section">
          <h3>
            <span>{laterMessage("sanitise.kept")}</span>
            <span className="paper-sanitise-report-count">{itemCount(keptCount(report, preview))}</span>
          </h3>
          <Lines shown={kept.shown} more={kept.more} kept />
        </section>
      )}
      <div className="paper-sanitise-report-actions">
        <MenuTrigger>
          <Button>{laterMessage("sanitise.export")}</Button>
          <Menu<SanitiseExportFormat>
            aria-label={laterMessage("sanitise.export")}
            items={[
              { id: "json", label: laterMessage("sanitise.export.json"), icon: "format-code" },
              { id: "text", label: laterMessage("sanitise.export.text"), icon: "file" },
            ]}
            onAction={props.onExport}
            platform={props.keys}
          />
        </MenuTrigger>
        <Button variant="ghost" onPress={props.onCopy}>
          {laterMessage("sanitise.copy")}
        </Button>
      </div>
    </div>
  );
}

/** The report: docked in the inspector, or a sheet at the large detent on a phone. */
export function SanitiseReportPanel(props: SanitiseReportPanelProps): ReactNode {
  const asSheet = usePhoneLayout(props.isOpen);
  const subtitle = props.unsaved ? laterMessage("sanitise.report.when", { time: props.when }) : props.when;
  if (asSheet) {
    return (
      <BottomSheet
        isOpen={props.isOpen}
        onOpenChange={(open) => {
          if (!open) props.onClose();
        }}
        title={laterMessage("sanitise.report.title")}
        description={subtitle}
        closeLabel={laterMessage("sanitise.report.close")}
        defaultDetent="large"
      >
        <Body {...props} />
      </BottomSheet>
    );
  }
  if (!props.isOpen) return null;
  return (
    <DockedPanel
      title={laterMessage("sanitise.report.title")}
      subtitle={subtitle}
      closeLabel={laterMessage("sanitise.report.close")}
      onClose={props.onClose}
    >
      <Body {...props} />
    </DockedPanel>
  );
}
