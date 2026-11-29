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

  it("waits for the edit a check leads to, which is tracked only once the check has ended", async () => {
    const checks = new Checks();
    const events: string[] = [];
    const check = checks.track(Promise.resolve("valid"));
    void check.then(() => {
      // The layer hands the value over after the check, and the host tracks that edit.
      void checks.track(
        new Promise<void>((resolve) =>
          setTimeout(() => {
            events.push("edit");
            resolve();
          }, 5),
        ),
      );
    });
    await checks.settled();
    events.push("settled");
    expect(events).toEqual(["edit", "settled"]);
  });
});
