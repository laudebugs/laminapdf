import type { Op, Violation } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { bannerFor, ConflictGate, type ConflictQuestion, isLocking } from "./conflict.ts";
import type { FormBanner } from "./rules.ts";

const op = { op: "setInfo", args: {} } as Op;
const violation = (restriction: string) => ({ restriction }) as unknown as Violation;

/** A gate over a planner that answers `answers` in turn, recording what it asks and shows. */
function gate(answers: Violation[][]) {
  const asked: ConflictQuestion[] = [];
  const banners: FormBanner[] = [];
  const seen = { question: undefined as ConflictQuestion | undefined };
  const queue = [...answers];
  const made = new ConflictGate({
    planner: () => ({ wouldViolate: async () => queue.shift() ?? [] }),
    onQuestion: (q) => {
      seen.question = q;
      if (q !== undefined) asked.push(q);
    },
    onBanner: (b) => banners.push(b),
    hasBanner: () => banners.length > 0,
  });
  /** Answers the open question, once it is asked. */
  const reply = async (yes: boolean) => {
    // A bounded wait: a question that is never asked fails here, saying so, not at the test's timeout.
    for (let tries = 0; seen.question === undefined; tries++) {
      if (tries > 200) throw new Error("no question was asked");
      await new Promise((r) => setTimeout(r));
    }
    made.answer(yes);
  };
  return { made, asked, banners, reply };
}

describe("what a change asks", () => {
  it("asks nothing when saving would break no signature", async () => {
    const { made, asked } = gate([[]]);
    expect(await made.confirm([op], "name")).toBe(true);
    expect(asked).toEqual([]);
  });

  it("asks about a certification once, shows its banner, and then lets changes through", async () => {
    const { made, asked, banners, reply } = gate([[violation("docMdp")], [violation("docMdp")]]);
    const first = made.confirm([op], "name");
    await reply(true);
    expect(await first).toBe(true);
    expect(await made.confirm([op], "other")).toBe(true);
    expect(asked).toEqual([{ label: "name", kind: "certified" }]);
    expect(banners.map((b) => b.kind)).toEqual(["certified"]);
  });

  it("asks about a lock every time, whatever was agreed before", async () => {
    const lock = [violation("fieldMdp")];
    const { made, asked, reply } = gate([[violation("docMdp")], lock, lock]);
    const cert = made.confirm([op], "a");
    await reply(true);
    await cert;
    for (const label of ["b", "c"]) {
      const next = made.confirm([op], label);
      await reply(true);
      expect(await next).toBe(true);
    }
    expect(asked.map((q) => [q.label, q.kind])).toEqual([
      ["a", "certified"],
      ["b", "locked"],
      ["c", "locked"],
    ]);
  });

  it("shows no banner for a file signed for approval when a lock is agreed to", async () => {
    const { made, banners, reply } = gate([[violation("fieldMdp")]]);
    const next = made.confirm([op], "name");
    await reply(true);
    expect(await next).toBe(true);
    expect(banners).toEqual([]);
  });

  it("refuses the change on Cancel, and shows no banner", async () => {
    const { made, banners, reply } = gate([[violation("signedWidget")]]);
    const next = made.confirm([op], "name");
    await reply(false);
    expect(await next).toBe(false);
    expect(banners).toEqual([]);
  });
});

describe("a change made when nothing may be asked", () => {
  it("goes through when it breaks nothing, and is refused, with no question, when it would ask", async () => {
    const free = gate([[]]);
    expect(await free.made.confirm([op], "name", false)).toBe(true);
    const locked = gate([[violation("fieldMdp")]]);
    expect(await locked.made.confirm([op], "name", false)).toBe(false);
    expect(locked.asked).toEqual([]);
  });
});

describe("the banner", () => {
  it("is for usage rights or a certification, and never for a lock alone", () => {
    expect(bannerFor([violation("fieldMdp"), violation("signedWidget")])).toBeUndefined();
    expect(bannerFor([violation("docMdp")])?.kind).toBe("certified");
    expect(bannerFor([violation("docMdp"), violation("usageRights")])?.kind).toBe("usage-rights");
    expect(isLocking([violation("docMdp")])).toBe(false);
    expect(isLocking([violation("signedWidget")])).toBe(true);
  });
});
