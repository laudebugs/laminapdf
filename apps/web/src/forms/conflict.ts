// What a form change asks before it goes in on a file a signature protects (Paper P01, P05): the
// save planner is asked (`wouldViolate`), and a certification or a lock the change breaks opens the
// conflict dialog. Agreeing to break a certification is asked once; a lock is asked every time,
// whatever was agreed before. The banner shows only for a certification (DocMDP) or usage rights:
// a file signed for approval saves append-only and has none. Fill & Sign and Form design share it.

import type { Op, Violation } from "@laminapdf/sdk";
import type { FormBanner } from "./rules.ts";

/** What the dialog asks about: a field or change, and why it asks. */
export interface ConflictQuestion {
  readonly label: string;
  readonly kind: "certified" | "locked";
}

/** What the gate needs of its host. */
export interface ConflictHost {
  /** The save planner's probe, once the document is there. */
  readonly planner: () => { wouldViolate(ops: Op[]): Promise<Violation[]> } | undefined;
  /** The dialog's question changed: `undefined` closes it. */
  readonly onQuestion: (question: ConflictQuestion | undefined) => void;
  /** A change the signature forbids was agreed: the banner says what saving breaks. */
  readonly onBanner: (banner: FormBanner) => void;
  /** Whether a banner shows already. */
  readonly hasBanner: () => boolean;
}

/** Whether `violations` hold a field lock or a signed signature field's widget. */
export function isLocking(violations: readonly Violation[]): boolean {
  return violations.some((v) => v.restriction === "fieldMdp" || v.restriction === "signedWidget");
}

/** The banner `violations` call for: usage rights, or a certification; none for locks alone. */
export function bannerFor(violations: readonly Violation[]): FormBanner | undefined {
  if (violations.some((v) => v.restriction === "usageRights")) return { kind: "usage-rights", violations };
  if (violations.some((v) => v.restriction === "docMdp")) return { kind: "certified", violations };
  return undefined;
}

/** The questions one document's changes ask, and what was agreed. */
export class ConflictGate {
  readonly #host: ConflictHost;
  #agreed = false;
  #answer: ((yes: boolean) => void) | undefined;

  constructor(host: ConflictHost) {
    this.#host = host;
  }

  /** The person agreed to change a certified file: no certification question is asked again. */
  get agreed(): boolean {
    return this.#agreed;
  }

  /**
   * Whether `ops` may go in: asks when saving them would break a signature, and shows the banner
   * once agreed. With `ask` false nothing is asked and a change that needs a question is refused.
   */
  async confirm(ops: Op[], label: string, ask = true): Promise<boolean> {
    const planner = this.#host.planner();
    if (planner === undefined) return true;
    const violations = await planner.wouldViolate(ops);
    if (violations.length === 0) return true;
    const locking = isLocking(violations);
    if (!locking && this.#agreed) return true;
    if (!ask) return false;
    const yes = await this.ask(label, locking ? "locked" : "certified");
    if (yes) this.showBanner(violations);
    return yes;
  }

  /** Opens the dialog for `label`; resolves to the answer. Agreeing to a certified file's change is remembered. */
  ask(label: string, kind: ConflictQuestion["kind"]): Promise<boolean> {
    this.#answer?.(false);
    this.#host.onQuestion({ label, kind });
    return new Promise((resolve) => {
      this.#answer = (yes) => {
        this.#answer = undefined;
        this.#host.onQuestion(undefined);
        if (yes && kind === "certified") this.#agreed = true;
        resolve(yes);
      };
    });
  }

  /** The dialog's answer: Apply anyway (`yes`) or Cancel. */
  answer(yes: boolean): void {
    this.#answer?.(yes);
  }

  /** Withdraws the question as a Cancel. */
  cancel(): void {
    this.#answer?.(false);
  }

  /** Shows the banner `violations` call for, unless one shows already. */
  showBanner(violations: readonly Violation[]): void {
    const banner = this.#host.hasBanner() ? undefined : bannerFor(violations);
    if (banner !== undefined) this.#host.onBanner(banner);
  }
}
