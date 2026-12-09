import { describe, expect, it } from "vitest";
import { eachFrame } from "../src/state/hooks.ts";

/** A store that tells its listeners of each `change()`, and animation frames run by `next()`. */
function storeAndFrames() {
  const listeners = new Set<() => void>();
  const store = {
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    change: () => {
      for (const listener of listeners) listener();
    },
  };
  let asked = new Map<number, () => void>();
  let id = 0;
  const frames = {
    request: (run: () => void) => {
      id += 1;
      asked.set(id, run);
      return id;
    },
    cancel: (cancelled: number) => asked.delete(cancelled),
    next: () => {
      const due = asked;
      asked = new Map();
      for (const run of due.values()) run();
    },
  };
  return { store, frames };
}

describe("a store heard once a frame", () => {
  it("tells its listener once a frame of every change in it", () => {
    const { store, frames } = storeAndFrames();
    let heard = 0;
    const subscribe = eachFrame(store.subscribe, frames);
    subscribe(() => {
      heard += 1;
    });
    store.change();
    store.change();
    store.change();
    const beforeFrame = heard;
    frames.next();
    store.change();
    frames.next();
    expect([beforeFrame, heard]).toEqual([0, 2]);
  });

  it("tells nothing once unsubscribed, a frame already asked for included", () => {
    const { store, frames } = storeAndFrames();
    let heard = 0;
    const subscribe = eachFrame(store.subscribe, frames);
    const stop = subscribe(() => {
      heard += 1;
    });
    store.change();
    stop();
    frames.next();
    store.change();
    frames.next();
    expect(heard).toBe(0);
  });
});
