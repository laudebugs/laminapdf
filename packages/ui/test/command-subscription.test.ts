import { describe, expect, it } from "vitest";
import { sharedSubscription } from "../src/commands/react.tsx";
import type { CommandRegistry } from "../src/commands/registry.ts";
import type { CommandContext } from "../src/commands/types.ts";

/** A store that counts the listeners subscribed to it, and tells them of `change()`. */
function countedStore() {
  const listeners = new Set<() => void>();
  return {
    subscribed: 0,
    subscribe(listener: () => void) {
      this.subscribed += 1;
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    get listening() {
      return listeners.size;
    },
    change() {
      for (const listener of [...listeners]) listener();
    },
  };
}

/** A registry, and a context whose reader, viewer, history and edit session are counted stores. */
function storesOfAContext() {
  const registry = countedStore();
  const history = countedStore();
  const viewer = Object.assign(countedStore(), { history });
  const reader = countedStore();
  const edits = countedStore();
  const context = { reader, viewer, edits } as unknown as CommandContext;
  return { registry, context, all: [registry, reader, viewer, history, edits] };
}

describe("the subscription the commands' views share", () => {
  it("subscribes to each store once, however many buttons listen", () => {
    const { registry, context, all } = storesOfAContext();
    const subscribe = sharedSubscription(registry as unknown as CommandRegistry, context);
    for (let button = 0; button < 40; button += 1) subscribe(() => undefined);
    expect(all.map((store) => store.subscribed)).toEqual([1, 1, 1, 1, 1]);
  });

  it("tells every listener of a change of any store", () => {
    const { registry, context, all } = storesOfAContext();
    const subscribe = sharedSubscription(registry as unknown as CommandRegistry, context);
    let heard = 0;
    subscribe(() => {
      heard += 1;
    });
    subscribe(() => {
      heard += 1;
    });
    for (const store of all) store.change();
    expect(heard).toBe(10);
  });

  it("stops listening to the stores when the last listener goes, and starts again for the next", () => {
    const { registry, context, all } = storesOfAContext();
    const subscribe = sharedSubscription(registry as unknown as CommandRegistry, context);
    const stops = [subscribe(() => undefined), subscribe(() => undefined)];
    for (const stop of stops) stop();
    const listeningAfter = all.map((store) => store.listening);
    subscribe(() => undefined);
    expect([listeningAfter, all.map((store) => store.subscribed)]).toEqual([
      [0, 0, 0, 0, 0],
      [2, 2, 2, 2, 2],
    ]);
  });
});
