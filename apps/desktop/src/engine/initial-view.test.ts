// A file's initial view on the desktop: the page it asks to open at is shown unless the reader has
// moved, and a document without one, or one that can't say, leaves the view alone.
import { describe, expect, it, vi } from "vitest";
import { applyInitialView } from "./open.ts";

const TARGET = { page: 2, kind: "fit" };

/** A viewer at `state`, and a client that answers `opening`. */
function parts(opening: unknown, state = { currentPage: 0, scrollTop: 0 }) {
  const viewer = { getState: () => state, goToDestination: vi.fn() };
  const client = {
    current: { doc: 1 },
    initialView: vi.fn(() => (opening instanceof Error ? Promise.reject(opening) : Promise.resolve(opening))),
  };
  return { viewer, client };
}

describe("the initial view when a file opens", () => {
  it("should go to the page the file asks to open at", async () => {
    const { viewer, client } = parts({ open: { kind: "page", target: TARGET } });
    await applyInitialView(client as never, viewer as never);
    expect(viewer.goToDestination).toHaveBeenCalledWith(TARGET);
  });

  it("should leave the view alone once the reader has moved", async () => {
    const { viewer, client } = parts({ open: { kind: "page", target: TARGET } }, { currentPage: 3, scrollTop: 0 });
    await applyInitialView(client as never, viewer as never);
    expect(viewer.goToDestination).not.toHaveBeenCalled();
  });

  it("should leave the view alone when another document shows by the time the file answers", async () => {
    const { viewer, client } = parts({ open: { kind: "page", target: TARGET } });
    client.initialView.mockImplementation(() => {
      client.current = { doc: 2 };
      return Promise.resolve({ open: { kind: "page", target: TARGET } });
    });
    await applyInitialView(client as never, viewer as never);
    expect(viewer.goToDestination).not.toHaveBeenCalled();
  });

  it("should leave the view alone for a file that asks for nothing, or can't say", async () => {
    const none = parts({ open: { kind: "default" } });
    const broken = parts(new Error("unreadable"));
    await applyInitialView(none.client as never, none.viewer as never);
    await applyInitialView(broken.client as never, broken.viewer as never);
    expect([none.viewer.goToDestination.mock.calls.length, broken.viewer.goToDestination.mock.calls.length]).toEqual([
      0, 0,
    ]);
  });
});
