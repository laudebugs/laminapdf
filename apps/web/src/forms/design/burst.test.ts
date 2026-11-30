import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Burst, KEY_QUIET_MS } from "./burst.ts";
import type { Place } from "./rules.ts";

const place = (widget: string, x: number): Place => ({ widget, page: 0, rect: [x, 0, x + 10, 10] });

/** A burst whose steps are recorded as `[widgets and their x, ask]`. */
function recorded() {
  const steps: { places: [string, number][]; ask: boolean }[] = [];
  const burst = new Burst(async (places, ask) => {
    steps.push({ places: places.map((p) => [p.widget, p.rect[0]]), ask });
  });
  return { burst, steps };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("key moves in a burst", () => {
  it("make one step, from the last place of each widget, once the presses stop", async () => {
    const { burst, steps } = recorded();
    for (const x of [1, 2, 3, 4]) void burst.add([place("a", x)], "key");
    await vi.advanceTimersByTimeAsync(KEY_QUIET_MS - 1);
    expect(steps).toEqual([]);
    await vi.advanceTimersByTimeAsync(2);
    expect(steps).toEqual([{ places: [["a", 4]], ask: true }]);
  });

  it("wait longer for each press that follows", async () => {
    const { burst, steps } = recorded();
    void burst.add([place("a", 1)], "key");
    await vi.advanceTimersByTimeAsync(KEY_QUIET_MS - 50);
    void burst.add([place("a", 2)], "key");
    await vi.advanceTimersByTimeAsync(KEY_QUIET_MS - 50);
    expect(steps).toEqual([]);
    await vi.advanceTimersByTimeAsync(100);
    expect(steps).toHaveLength(1);
  });

  it("are made with a drag that follows, as one step", async () => {
    const { burst, steps } = recorded();
    void burst.add([place("a", 1)], "key");
    await burst.add([place("b", 7)], "pointer");
    expect(steps).toEqual([
      {
        places: [
          ["a", 1],
          ["b", 7],
        ],
        ask: true,
      },
    ]);
  });
});

describe("what settles them", () => {
  it("makes them at once when told to flush, as a save, a copy or an edit does, and only once", async () => {
    const { burst, steps } = recorded();
    void burst.add([place("a", 1)], "key");
    await burst.flush();
    await vi.advanceTimersByTimeAsync(KEY_QUIET_MS * 2);
    expect(steps).toHaveLength(1);
  });

  it("make nothing when none wait", async () => {
    const { burst, steps } = recorded();
    await burst.flush();
    expect(steps).toEqual([]);
  });

  it("are made without a question when the mode closes, so no dialog is opened that nothing shows", async () => {
    const { burst, steps } = recorded();
    void burst.add([place("a", 1)], "key");
    await burst.flush(false);
    expect(steps).toEqual([{ places: [["a", 1]], ask: false }]);
  });

  it("are forgotten when an undo took the ground from under them, and the timer makes nothing", async () => {
    const { burst, steps } = recorded();
    void burst.add([place("a", 1)], "key");
    burst.drop();
    expect(burst.size).toBe(0);
    await vi.advanceTimersByTimeAsync(KEY_QUIET_MS * 2);
    expect(steps).toEqual([]);
  });

  it("keep steps in order: a flush waits for the step before it", async () => {
    const order: string[] = [];
    let release: () => void = () => undefined;
    const burst = new Burst(async (places) => {
      order.push(`start ${places[0]?.widget}`);
      if (places[0]?.widget === "a") await new Promise<void>((r) => (release = r));
      order.push(`end ${places[0]?.widget}`);
    });
    const first = burst.add([place("a", 1)], "pointer");
    const second = burst.add([place("b", 2)], "pointer");
    await vi.advanceTimersByTimeAsync(0);
    expect(order).toEqual(["start a"]);
    release();
    await Promise.all([first, second]);
    expect(order).toEqual(["start a", "end a", "start b", "end b"]);
  });
});
