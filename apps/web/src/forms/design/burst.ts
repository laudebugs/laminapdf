// Key moves of a field made in quick succession are one undo step: they wait until the presses
// stop for a moment, and anything that would change the document first (a save, an undo, another
// edit, leaving the mode) settles them. This holds the waiting moves and the rule for when they are
// made; the controller says how. It imports no package value, so it runs in Node with the app's tests.

import { mergePlaces, type Place } from "./rules.ts";

/** How long key presses are a burst: the step they make waits this long after the last. */
export const KEY_QUIET_MS = 350;

/** Makes `places` as one step; `ask` says whether it may open a question about a signature (not once the mode is closed). */
type Make = (places: readonly Place[], ask: boolean) => Promise<void>;

/** The moves waiting to be made. */
export class Burst {
  readonly #make: Make;
  #waiting = new Map<string, Place>();
  #timer: ReturnType<typeof setTimeout> | undefined;
  #making: Promise<void> = Promise.resolve();

  constructor(make: Make) {
    this.#make = make;
  }

  /** How many widgets have a move waiting. */
  get size(): number {
    return this.#waiting.size;
  }

  /** Adds `places`: key presses wait for the next to follow; a drag or typed position is made now, with what waits. */
  add(places: readonly Place[], source: "pointer" | "key"): Promise<void> {
    this.#waiting = mergePlaces(this.#waiting, places);
    clearTimeout(this.#timer);
    if (source === "pointer") return this.flush();
    this.#timer = setTimeout(() => void this.flush().catch(() => undefined), KEY_QUIET_MS);
    return Promise.resolve();
  }

  /** Makes what waits as one step now; resolves once it is made. `ask` false drops it when a signature would need a question. */
  flush(ask = true): Promise<void> {
    clearTimeout(this.#timer);
    const places = [...this.#waiting.values()];
    this.#waiting = new Map();
    // Steps follow each other: a later flush waits for the one before.
    this.#making = this.#making
      .catch(() => undefined)
      .then(() => (places.length === 0 ? undefined : this.#make(places, ask)));
    return this.#making;
  }

  /** Forgets what waits: an edit made elsewhere (an undo) took the ground from under it. */
  drop(): void {
    clearTimeout(this.#timer);
    this.#waiting = new Map();
  }
}
