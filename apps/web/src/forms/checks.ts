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

  /** Resolves once every check that was in flight when this was called has settled. */
  async settled(): Promise<void> {
    await Promise.allSettled([...this.#flying]);
  }
}
