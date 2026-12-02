import { describe, expect, it, vi } from "vitest";
import { readOffer } from "./export.tsx";

describe("Export…'s offer to sanitise first", () => {
  it("reads nothing where the reader can't sanitise", async () => {
    const view = vi.fn(() => Promise.reject(new Error("unused")));
    expect(await readOffer({ view } as never, undefined)).toBeUndefined();
    expect(view).not.toHaveBeenCalled();
  });

  it("previews the attachments and the scripts where it can", async () => {
    const previewSanitise = vi.fn(() => Promise.resolve({ attachments: [], activeContent: [] }));
    const view = vi.fn(() => Promise.resolve({ client: { previewSanitise } }));
    await readOffer({ view } as never, () => undefined);
    expect(previewSanitise).toHaveBeenCalledWith(["attachments", "active-content"]);
  });
});
