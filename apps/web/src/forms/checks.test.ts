import { describe, expect, it } from "vitest";
import { Checks } from "./checks.ts";

describe("checks in flight", () => {
  it("settles only after a check that was started has finished, refused or not", async () => {
    const checks = new Checks();
    let finish: (v: string) => void = () => undefined;
    const slow = checks.track(new Promise<string>((resolve) => (finish = resolve)));
    const order: string[] = [];
    const waiting = checks.settled().then(() => order.push("settled"));
    await Promise.resolve();
    order.push("before");
    finish("refused");
    await waiting;
    expect([order, await slow]).toEqual([["before", "settled"], "refused"]);
  });

  it("settles at once when nothing is in flight, and after a check that fails", async () => {
    const checks = new Checks();
    await checks.settled();
    checks.track(Promise.reject(new Error("x"))).catch(() => undefined);
    await expect(checks.settled()).resolves.toBeUndefined();
  });
});
