// The script report (Paper P02), under Fill & Sign's toolbar when a form has scripts Lamina PDF
// skipped: what it handled natively, what it skipped and which fields to check by hand. Details
// opens the list of every script. No script runs (ADR 0021); the notice only reports.

import type { ReactNode } from "react";
import { Button } from "../components/button.js";
import { Notice } from "../components/notice.js";
import { laterList, laterMessage } from "../later-messages.js";
import { Dialog } from "../overlays/dialog.js";

/** One script of the form in the Details panel. */
export interface ScriptRow {
  /** What it belongs to: the field's name, "Page 1", "The document". */
  readonly where: string;
  /** What fires it: "Format", "When it opens". */
  readonly what: string;
  /** Whether Lamina PDF did what it says (`handled`), or skipped it (`skipped`, and `xfa`'s are always skipped). */
  readonly state: "handled" | "skipped" | "xfa";
}

/** What the notice and its panel say about a form's scripts. */
export interface ScriptReport {
  readonly handled: number;
  readonly skipped: number;
  /** The fields with a skipped script, by name, once each: what to check by hand. */
  readonly fields: readonly string[];
  /** Every script, skipped ones first. */
  readonly rows: readonly ScriptRow[];
}

/** Props of `ScriptNotice`. */
export interface ScriptNoticeProps {
  readonly report: ScriptReport;
  /** Details was pressed. */
  readonly onDetails: () => void;
  /** Dismiss notice was pressed. */
  readonly onDismiss: () => void;
}

/** The notice: the plain words, then Details and Dismiss notice. */
export function ScriptNotice({ report, onDetails, onDismiss }: ScriptNoticeProps): ReactNode {
  const total = report.handled + report.skipped;
  const values = { handled: report.handled, skipped: report.skipped, total };
  return (
    <section className="paper-form-scripts" aria-label={laterMessage("form.scripts.region")}>
      <Notice tone="warning" title={laterMessage("form.scripts.title")}>
        {report.fields.length === 0
          ? laterMessage("form.scripts.body.noFields", values)
          : laterMessage("form.scripts.body", { ...values, fields: laterList(report.fields) })}
      </Notice>
      <Button size={30} onPress={onDetails}>
        {laterMessage("form.scripts.details")}
      </Button>
      <Button size={30} onPress={onDismiss}>
        {laterMessage("form.scripts.dismiss")}
      </Button>
    </section>
  );
}

/** Props of `ScriptDetails`. */
export interface ScriptDetailsProps {
  /** Whether the panel is open. */
  readonly open: boolean;
  /** Every script, skipped ones first. */
  readonly rows: readonly ScriptRow[];
  /** Done, the close button or Escape was pressed. */
  readonly onClose: () => void;
}

/** The panel Details opens: each script, where it is and whether it was handled or skipped. */
export function ScriptDetails({ open, rows, onClose }: ScriptDetailsProps): ReactNode {
  return (
    <Dialog
      isOpen={open}
      onOpenChange={(isOpen) => {
        if (!isOpen) onClose();
      }}
      title={laterMessage("form.scripts.panel.title")}
      description={laterMessage("form.scripts.panel.description")}
      closeLabel={laterMessage("form.scripts.panel.close")}
      size="form"
      actions={
        <Button variant="primary" autoFocus onPress={onClose}>
          {laterMessage("form.scripts.panel.done")}
        </Button>
      }
    >
      <section
        className="paper-form-scripts-scroll"
        // biome-ignore lint/a11y/noNoninteractiveTabindex: a list that scrolls takes the keyboard
        tabIndex={0}
        aria-label={laterMessage("form.scripts.panel.list")}
      >
        <table className="paper-form-scripts-table">
          <thead>
            <tr>
              <th scope="col">{laterMessage("form.scripts.panel.where")}</th>
              <th scope="col">{laterMessage("form.scripts.panel.script")}</th>
              <th scope="col">{laterMessage("form.scripts.panel.state")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row, i) => (
              // The list is a report in a fixed order; its rows have no identity of their own.
              // biome-ignore lint/suspicious/noArrayIndexKey: a static report
              <tr key={i} data-state={row.state}>
                <th scope="row">{row.where}</th>
                <td>{row.what}</td>
                <td>
                  {laterMessage(
                    row.state === "handled"
                      ? "form.scripts.state.handled"
                      : row.state === "xfa"
                        ? "form.scripts.state.xfa"
                        : "form.scripts.state.skipped",
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
    </Dialog>
  );
}
