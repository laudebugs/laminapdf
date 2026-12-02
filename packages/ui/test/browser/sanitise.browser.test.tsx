import { afterEach, describe, expect, it } from "vitest";
import { type SanitiseReportData, SanitiseReportPanel } from "../../src/editing.ts";
import { cleanup, renderIn, settled } from "./render.tsx";

afterEach(cleanup);

const noop = () => {};

describe("the Sanitise report", () => {
  it("draws the first few hundred of a hundred thousand items and says how many more", async () => {
    const metadata = Array.from({ length: 100_000 }, (_, i) => ({ kind: "metadata-stream", object: i + 1 }));
    const report: SanitiseReportData = {
      schema: "laminapdf.sanitise/1",
      categories: ["history", "metadata"],
      kept: [],
      metadata,
      annotations: [],
      attachments: [],
      activeContent: [],
      hiddenContent: [],
      hiddenKept: [],
      history: [],
      warnings: [],
    };
    const started = performance.now();
    const host = renderIn(
      <SanitiseReportPanel
        state={{ report, preview: report, left: 0, at: new Date(0), signatures: 0 }}
        isOpen
        when="1 Jan 1970"
        unsaved={false}
        keys="mac"
        onExport={noop}
        onCopy={noop}
        onClose={noop}
      />,
    );
    await settled();
    expect(host.querySelectorAll(".paper-sanitise-report-items li")).toHaveLength(201);
    expect(host.textContent).toContain("and 99800 more");
    expect(performance.now() - started).toBeLessThan(5000);
  });
});
