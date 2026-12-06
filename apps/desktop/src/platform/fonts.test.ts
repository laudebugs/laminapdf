import type { SystemFont } from "@laminapdf/ui";
import { describe, expect, it, vi } from "vitest";
import type { DesktopShell } from "../engine/desktop-engine-client.ts";
import { desktopFonts } from "./fonts.ts";

const FACE: SystemFont = {
  id: 3,
  family: "Avenir Next",
  style: "Regular",
  weight: 400,
  italic: false,
  embeddable: true,
  size: 300_000,
};

describe("desktopFonts", () => {
  it("asks the main process for the list once", async () => {
    const invoke = vi.fn(async () => [FACE]);
    const fonts = desktopFonts({ invoke } as unknown as DesktopShell);
    await fonts.list();
    expect(await fonts.list()).toEqual([FACE]);
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it("asks again after a failed list", async () => {
    const invoke = vi.fn().mockRejectedValueOnce(new Error("no")).mockResolvedValueOnce([FACE]);
    const fonts = desktopFonts({ invoke } as unknown as DesktopShell);
    await expect(fonts.list()).rejects.toThrow("no");
    expect(await fonts.list()).toEqual([FACE]);
  });

  it("names the computer by its OS", () => {
    const shell = {} as DesktopShell;
    const agents = [
      "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)",
      "Mozilla/5.0 (Windows NT 10.0; Win64; x64)",
      "Mozilla/5.0 (X11; Linux x86_64)",
    ];
    expect(agents.map((agent) => desktopFonts(shell, agent).computer)).toEqual(["mac", "pc", "other"]);
  });

  it("reads a face's bytes by its id", async () => {
    const invoke = vi.fn(async () => new Uint8Array([0, 1, 0, 0]).buffer);
    const bytes = await desktopFonts({ invoke } as unknown as DesktopShell).read(3);
    expect([invoke.mock.calls[0], [...bytes]]).toEqual([
      ["system_font", { id: 3 }],
      [0, 1, 0, 0],
    ]);
  });
});
