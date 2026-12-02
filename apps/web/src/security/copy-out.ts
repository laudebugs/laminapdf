// Asking for a file's permissions password before its pages are copied out (#904): a file opened
// with an open password whose limits forbid copying (bit 5) can't give its pages to another
// document until its permissions password is given. The dialogs across files (documents.tsx) ask
// through this store, which CopyOutDialog draws; the password goes from the field to the caller's
// one try and is kept nowhere here.

import type { ExternalStore } from "@laminapdf/ui";
import type { CopyOutAsk } from "@laminapdf/ui/editing";

/** The question asked now, if any. */
export interface CopyOutState {
  readonly ask: CopyOutAsk | undefined;
}

/** Asks for permissions passwords, one question at a time. */
export class CopyOutAsker implements ExternalStore<CopyOutState> {
  #state: CopyOutState = { ask: undefined };
  #answer: ((password: string | undefined) => void) | undefined;
  readonly #listeners = new Set<() => void>();

  getState(): CopyOutState {
    return this.#state;
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /**
   * Asks for file `name`'s permissions password (`wrong`: the last one didn't match); resolves to
   * what was typed, or undefined when the person cancelled. The question stays until `done`, so a
   * wrong password is asked again in place.
   */
  ask(name: string, wrong: boolean): Promise<string | undefined> {
    // A second question answers the first as cancelled.
    this.#answer?.(undefined);
    return new Promise((resolve) => {
      this.#answer = resolve;
      this.#set({ ask: { name, wrong } });
    });
  }

  /** The person answered. */
  answer(password: string | undefined): void {
    const answer = this.#answer;
    this.#answer = undefined;
    if (password === undefined) this.#set({ ask: undefined });
    answer?.(password);
  }

  /** The question is settled: it closes. */
  done(): void {
    this.#answer?.(undefined);
    this.#answer = undefined;
    this.#set({ ask: undefined });
  }

  #set(next: CopyOutState): void {
    this.#state = next;
    for (const listener of [...this.#listeners]) listener();
  }
}

/** Whether `error` is the refusal of a page copy that needs the permissions password. */
export function needsOwner(error: unknown): boolean {
  return (
    typeof error === "object" && error !== null && (error as { code?: unknown }).code === "owner-password-required"
  );
}

/**
 * Runs `copy`; when it is refused for the permissions password, asks for it as `name`'s, gives it
 * with `authorise` (which throws `wrong-password` when it doesn't match, and asks again) and runs
 * `copy` again. Resolves whether it ran: false when the person cancelled.
 */
export async function withOwner(
  asker: CopyOutAsker,
  name: string,
  copy: () => Promise<void>,
  authorise: (password: string) => Promise<void>,
): Promise<boolean> {
  try {
    await copy();
    return true;
  } catch (error) {
    if (!needsOwner(error)) throw error;
  }
  let wrong = false;
  for (;;) {
    const password = await asker.ask(name, wrong);
    if (password === undefined) return false;
    try {
      await authorise(password);
      break;
    } catch (error) {
      if ((error as { code?: unknown }).code !== "wrong-password") {
        asker.done();
        throw error;
      }
      wrong = true;
    }
  }
  asker.done();
  await copy();
  return true;
}
