// The checks of entries in flight. A visit to a field ends with a check by the library; whatever asks
// "is anything refused?" (a save, a close, a send) waits for the checks a click just started, so it
// never reads the answer before the refusal is known. No package value is imported.

/** The checks in flight. */
export class Checks {
  readonly #flying = new Set<Promise<unknown>>();

  /** Tracks `check` until it settles; returns it. */
  track<T>(check: Promise<T>): Promise<T> {
    this.#flying.add(check);
    const done = () => this.#flying.delete(check);
    check.then(done, done);
    return check;
  }

  /**
   * Resolves once nothing is in flight: the checks, and the edits they lead to, which start only when a
   * check ends and so are tracked after this was called.
   */
  async settled(): Promise<void> {
    while (this.#flying.size > 0) {
      await Promise.allSettled([...this.#flying]);
      // A check's end starts its edit a moment later: look again after it has.
      await new Promise<void>((resolve) => setTimeout(resolve, 0));
    }
  }
}
