// Edit's row as a task strip: it starts with what has changed and Review edits, which opens the
// history and is off while nothing has changed; Redact and Protect sit at its end.

import { afterEach, describe, expect, it, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { ContentToolbar, type EditsSummary } from "../../src/editing.ts";
import { WithCommands } from "../commands.tsx";
import { FakeEdits } from "../fakes.ts";
import { cleanup, renderIn } from "./render.tsx";

afterEach(cleanup);

/** The row with `summary`, Review edits handled by `review`. */
function Row({ summary, review }: { summary: EditsSummary; review: () => void }) {
  return (
    <WithCommands edits={new FakeEdits()} content actions={{ "edit.history": review }}>
      <ContentToolbar tool="select" shape="rect" hint="Click an object you added to select it" summary={summary} />
    </WithCommands>
  );
}

const reviewButton = () =>
  [...document.querySelectorAll("button")].find((b) => b.textContent === "Review edits") as HTMLButtonElement;

describe("ContentToolbar's edits summary", () => {
  it("names what has changed, and Review edits opens the history", async () => {
    const review = vi.fn();
    renderIn(<Row summary={{ text: "2 edits on page 9", reviewable: true }} review={review} />);
    expect(document.querySelector(".paper-content-edits-text")?.textContent).toBe("2 edits on page 9");
    await userEvent.click(reviewButton());
    expect(review).toHaveBeenCalledOnce();
  });

  it("turns Review edits off while nothing has changed, and says why", () => {
    renderIn(<Row summary={{ text: "No edits yet", reviewable: false }} review={() => {}} />);
    expect(reviewButton().disabled).toBe(true);
    const describedBy = reviewButton().getAttribute("aria-describedby") ?? "";
    expect(document.getElementById(describedBy)?.textContent).toBe("No edits yet");
  });

  it("puts the summary first and the hint outside the row's flow", () => {
    renderIn(<Row summary={{ text: "No edits yet", reviewable: false }} review={() => {}} />);
    const row = document.querySelector(".paper-content-toolbar") as HTMLElement;
    expect(row.firstElementChild?.className).toBe("paper-content-edits");
    const hint = row.querySelector(".paper-content-page-hint") as HTMLElement;
    expect(getComputedStyle(hint).position).toBe("absolute");
  });
});
