// Protect document… and Remove protection… (Paper G06) from opening a dialog to the file written:
// what the file's protection is now (the status bar's item and the protection panel read it too),
// the Protect dialog's choices with a signed file's signatures and a PDF/A claim, protecting and
// saving or saving a protected copy, and the Remove protection dialog with its permissions
// password, checked before anything changes. The app gives the calls (`ProtectHost`): the web
// reader's document worker, the desktop's engine. A store, so the dialogs, the status item and
// the panel draw from one state.
//
// The passwords never enter the state: a dialog reads them from its own fields and passes them to
// one call, which hands them to the host and keeps no reference once it returns.

import { laterMessage } from "../later-messages.js";
import {
  canProtect,
  choicesFrom,
  DEFAULT_CHOICES,
  needsPermissionsPassword,
  type ProtectChoices,
  type ProtectionInfo,
  type ProtectOptions,
  type ProtectPasswords,
  type ProtectSignature,
  protectOptions,
  protectProblems,
  tiedChoices,
} from "./protect.js";

/** How the open document is protected now. */
export interface ProtectionNow {
  /** The file's protection; undefined when it isn't encrypted. */
  readonly info: ProtectionInfo | undefined;
  /** Whether the file asks for a password to open it. */
  readonly needsPassword: boolean;
  /** A protect or a removal waits for the next save. */
  readonly pending: "set" | "remove" | undefined;
  /** The choices of the protect waiting for the save (no password), when one waits. */
  readonly pendingChoices?: ProtectChoices | undefined;
  /** What the file's limits forbid now (`comment`, `edit`, `organise`, `fill`). */
  readonly forbidden?: readonly string[] | undefined;
}

/** What the flow asks of the app. */
export interface ProtectHost {
  /** How the document is protected now. */
  security(): Promise<ProtectionNow>;
  /** The signatures a rewrite of the document removes, named as the file names them. */
  signatures(): Promise<readonly ProtectSignature[]>;
  /** Whether the file says it meets PDF/A, which forbids encryption. */
  claimsPdfa(): Promise<boolean>;
  /**
   * Protects the document with `options` as one step (taking the PDF/A claim out first when
   * `removeClaim` says so), then saves it; `signed` says the person agreed to the signatures going.
   * Resolves true once the save has run: the step is made either way, and a save the person
   * cancelled or that failed says so itself (the step waits for the next save).
   */
  protect(options: ProtectOptions, how: { readonly removeClaim: boolean; readonly signed: boolean }): Promise<boolean>;
  /** Writes a protected copy of the document, which stays as it is; resolves whether it was written. */
  protectCopy(options: ProtectOptions, how: { readonly removeClaim: boolean }): Promise<boolean>;
  /** Checks `password` as the permissions password; throws `wrong-password` when it isn't. */
  authenticate(password: string): Promise<void>;
  /** Removes the protection as one step, which the next save writes. */
  remove(): Promise<void>;
}

/** The Protect dialog. */
export interface ProtectPhase {
  readonly phase: "protect";
  readonly choices: ProtectChoices;
  /** Opened to change a protected file's passwords or limits. */
  readonly change: boolean;
  /** The signatures protecting removes. */
  readonly signatures: readonly ProtectSignature[];
  /** The file says it meets PDF/A: protecting takes that claim out first. */
  readonly pdfa: boolean;
  /** What is running: the protect and save, or the copy. */
  readonly busy: "protect" | "copy" | undefined;
  /** Why the last try failed, in words. */
  readonly error: string | undefined;
}

/**
 * The dialog over the file's protection summary: Remove protection; Change protection, which asks
 * for the permissions password before Protect opens; or Enter the permissions password, which only
 * lifts the limits while the file is open.
 */
export type RemovePurpose = "remove" | "change" | "permit";

/** The Remove protection dialog, or one of its two siblings (`purpose`). */
export interface RemovePhase {
  readonly phase: "remove";
  readonly purpose: RemovePurpose;
  /** The permissions password was given after the file opened. */
  readonly given: boolean;
  readonly info: ProtectionInfo;
  readonly needsPassword: boolean;
  /** Whether the permissions password must be typed first. */
  readonly field: boolean;
  /** What is wrong with the field: a password that didn't match, or none typed. */
  readonly wrong: "wrong" | "empty" | undefined;
  readonly busy: boolean;
  readonly error: string | undefined;
}

/** Which dialog shows, and its state. */
export type ProtectDialogState =
  | { readonly phase: "closed" }
  | { readonly phase: "reading" }
  | ProtectPhase
  | RemovePhase
  | { readonly phase: "failed"; readonly reason: string };

/** What the dialogs, the status item and the panel draw. */
export interface ProtectState {
  readonly dialog: ProtectDialogState;
  /** How the file is protected, as last read; undefined until read. */
  readonly now: ProtectionNow | undefined;
  /** Whether the protection panel shows. */
  readonly panelOpen: boolean;
  /** The permissions password was given after the file opened (it lifted the limits). */
  readonly given: boolean;
}

const START: ProtectState = { dialog: { phase: "closed" }, now: undefined, panelOpen: false, given: false };

/** The error codes with words of their own. */
const KNOWN_ERRORS = [
  "encryption-pdfa-conflict",
  "owner-password-required",
  "encryption-no-password",
  "encryption-no-entropy",
  "edit-diverged",
  "edit-forbidden",
  "protection-pending",
] as const;

/** The desktop shell's kinds for a refusal whose message is the engine's own code. */
const REFUSALS: ReadonlySet<string> = new Set(["edit-refused", "save-refused"]);

/**
 * An error's code: a Lamina PDF error's `code`, or the desktop engine's, which it sends as its
 * message (the shell's error then names only the refusal's kind, `edit-refused` or `save-refused`).
 */
export function errorCode(error: unknown): string | undefined {
  if (typeof error !== "object" || error === null) return undefined;
  const { code, message } = error as { code?: unknown; message?: unknown };
  const sent = typeof message === "string" && /^[a-z]+(-[a-z]+)+$/.test(message) ? message : undefined;
  if (typeof code === "string") return REFUSALS.has(code) ? (sent ?? code) : code;
  return sent;
}

/** Why a protect failed, in words; a raw message never reaches the person (it could hold anything). */
function protectWords(error: unknown): string {
  const code = errorCode(error);
  const known = KNOWN_ERRORS.find((k) => k === code);
  return laterMessage(known === undefined ? "protect.error.other" : `protect.error.${known}`);
}

/** The flow over `host`. */
export class ProtectFlow {
  readonly #host: ProtectHost;
  readonly #listeners = new Set<() => void>();
  #state: ProtectState = START;
  /** Counts openings, so an answer for one since closed changes nothing. */
  #turn = 0;
  /** The steps that changed the protection, by ID (`noteProtectionStep`). */
  readonly #protectionSteps = new Set<number>();
  /** Those of them done, as last followed. */
  #done = "";
  /** A save was running when the history was last followed. */
  #saving = false;

  constructor(host: ProtectHost) {
    this.#host = host;
  }

  /** The dialogs', the status item's and the panel's state now. */
  getState = (): ProtectState => this.#state;

  /** Calls `listener` whenever the state changes; returns the function that stops it. */
  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  /** Reads how the file is protected now, for the status item and the panel. */
  async refresh(): Promise<ProtectionNow | undefined> {
    try {
      const now = await this.#host.security();
      const shown = now.info !== undefined || now.pending !== undefined;
      // A file no longer opened with the permissions password (another opened, or saved without
      // protection) has had none given.
      const given = this.#state.given && now.info?.openedWith === "owner";
      this.#set({ now, given, ...(shown ? {} : { panelOpen: false }) });
      return now;
    } catch {
      return undefined;
    }
  }

  /**
   * Opens Protect document…. A protected file whose protection may change opens it with its
   * limits; one that needs the permissions password first opens Remove protection's summary,
   * whose Change passwords or limits… asks for it.
   */
  async openProtect(): Promise<void> {
    const turn = ++this.#turn;
    this.#set({ dialog: { phase: "reading" } });
    const now = await this.refresh();
    if (turn !== this.#turn) return;
    if (now === undefined) {
      this.#set({ dialog: { phase: "failed", reason: laterMessage("protect.error.other") } });
      return;
    }
    if (now.info !== undefined && needsPermissionsPassword(now.info)) {
      this.#showRemove(now.info, now.needsPassword, "change");
      return;
    }
    // A protect waiting for the save is what changes now: the dialog starts from its choices.
    const choices =
      now.pendingChoices ?? (now.info === undefined ? DEFAULT_CHOICES : choicesFrom(now.info, now.needsPassword));
    await this.#showProtect(choices, now.info !== undefined || now.pendingChoices !== undefined, turn);
  }

  /** Reads what the Protect dialog warns of, then shows it with `choices`. */
  async #showProtect(choices: ProtectChoices, change: boolean, turn: number): Promise<void> {
    const [signatures, pdfa] = await Promise.all([
      this.#host.signatures().catch(() => []),
      this.#host.claimsPdfa().catch(() => false),
    ]);
    if (turn !== this.#turn) return;
    this.#set({
      dialog: { phase: "protect", choices, change, signatures, pdfa, busy: undefined, error: undefined },
    });
  }

  /** Opens Remove protection…; nothing happens for a file that isn't protected. */
  async openRemove(): Promise<void> {
    const turn = ++this.#turn;
    this.#set({ dialog: { phase: "reading" } });
    const now = await this.refresh();
    if (turn !== this.#turn) return;
    if (now?.info === undefined) {
      this.#set({ dialog: { phase: "closed" } });
      return;
    }
    this.#showRemove(now.info, now.needsPassword, "remove");
  }

  /**
   * Opens Enter the permissions password…, which lifts the file's limits while it is open (the
   * file doesn't change); nothing happens when no limit binds whoever opened it.
   */
  async openPermit(): Promise<void> {
    const turn = ++this.#turn;
    this.#set({ dialog: { phase: "reading" } });
    const now = await this.refresh();
    if (turn !== this.#turn) return;
    if (now?.info === undefined || !needsPermissionsPassword(now.info)) {
      this.#set({ dialog: { phase: "closed" } });
      return;
    }
    this.#showRemove(now.info, now.needsPassword, "permit");
  }

  #showRemove(info: ProtectionInfo, needsPassword: boolean, purpose: RemovePurpose): void {
    this.#set({
      dialog: {
        phase: "remove",
        purpose,
        given: this.#state.given,
        info,
        needsPassword,
        field: needsPermissionsPassword(info),
        wrong: undefined,
        busy: false,
        error: undefined,
      },
    });
  }

  /** Changes the Protect dialog's choices. */
  choose(next: Partial<ProtectChoices>): void {
    const { dialog } = this.#state;
    if (dialog.phase !== "protect" || dialog.busy !== undefined) return;
    this.#set({ dialog: { ...dialog, choices: tiedChoices(dialog.choices, next), error: undefined } });
  }

  /**
   * Protects with `passwords` and the dialog's choices: and saves (`copy` false), or writes a
   * protected copy. Resolves whether it went ahead: false when the fields have a problem (the
   * dialog shows it), the person cancelled the save, or it failed (the dialog says why).
   */
  async protect(passwords: ProtectPasswords, copy: boolean): Promise<boolean> {
    const { dialog } = this.#state;
    if (dialog.phase !== "protect" || dialog.busy !== undefined) return false;
    if (!canProtect(protectProblems(dialog.choices, passwords))) return false;
    const options = protectOptions(dialog.choices, passwords);
    const turn = this.#turn;
    this.#set({ dialog: { ...dialog, busy: copy ? "copy" : "protect", error: undefined } });
    try {
      const done = copy
        ? await this.#host.protectCopy(options, { removeClaim: dialog.pdfa })
        : await this.#host.protect(options, { removeClaim: dialog.pdfa, signed: dialog.signatures.length > 0 });
      if (turn !== this.#turn) return done;
      if (done) this.#closeNow();
      else this.#set({ dialog: { ...dialog, busy: undefined } });
      if (done && !copy) void this.refresh();
      return done;
    } catch (error) {
      if (turn === this.#turn) {
        const pdfa = dialog.pdfa || errorCode(error) === "encryption-pdfa-conflict";
        this.#set({ dialog: { ...dialog, pdfa, busy: undefined, error: protectWords(error) } });
      }
      return false;
    }
  }

  /**
   * Remove protection: checks `password` as the permissions password first when the field shows
   * (a wrong one changes nothing), then removes the protection as one step. A file the core still
   * refuses shows the field.
   */
  async remove(password: string): Promise<boolean> {
    const authorised = await this.#authorise(password);
    if (!authorised) return false;
    const dialog = this.#state.dialog as RemovePhase;
    const turn = this.#turn;
    try {
      await this.#host.remove();
      if (turn === this.#turn) this.#closeNow();
      void this.refresh();
      return true;
    } catch (error) {
      if (turn !== this.#turn) return false;
      if (errorCode(error) === "owner-password-required") {
        this.#set({ dialog: { ...dialog, field: true, busy: false, wrong: undefined } });
      } else {
        this.#set({
          dialog: { ...dialog, busy: false, error: laterMessage("remove.failed", { reason: protectWords(error) }) },
        });
      }
      return false;
    }
  }

  /**
   * Change passwords or limits…: the permissions password first when the field shows, then
   * Protect, pre-filled with the protect waiting for the save, else the file's protection.
   */
  async change(password: string): Promise<boolean> {
    if (!(await this.#authorise(password))) return false;
    const dialog = this.#state.dialog as RemovePhase;
    const pending = this.#state.now?.pendingChoices;
    await this.#showProtect(pending ?? choicesFrom(dialog.info, dialog.needsPassword), true, this.#turn);
    return true;
  }

  /** Enter the permissions password…: checks `password`, which lifts the limits; the dialog closes once it does. */
  async permit(password: string): Promise<boolean> {
    if (!(await this.#authorise(password))) return false;
    this.#closeNow();
    return true;
  }

  /**
   * Checks `password` when the Remove dialog's field shows; true when the protection may change.
   * The dialog is busy meanwhile, and says what was wrong.
   */
  async #authorise(password: string): Promise<boolean> {
    const { dialog } = this.#state;
    if (dialog.phase !== "remove" || dialog.busy) return false;
    if (!dialog.field) return true;
    if (password === "") {
      this.#set({ dialog: { ...dialog, wrong: "empty" } });
      return false;
    }
    const turn = this.#turn;
    this.#set({ dialog: { ...dialog, busy: true, wrong: undefined, error: undefined } });
    try {
      await this.#host.authenticate(password);
      if (turn !== this.#turn) return false;
      this.#set({ given: true, dialog: { ...dialog, field: false, given: true, busy: false, wrong: undefined } });
      void this.refresh();
      return true;
    } catch (error) {
      if (turn !== this.#turn) return false;
      const wrong = errorCode(error) === "wrong-password";
      this.#set({
        dialog: {
          ...dialog,
          busy: false,
          wrong: wrong ? "wrong" : undefined,
          error: wrong ? undefined : laterMessage("remove.failed", { reason: protectWords(error) }),
        },
      });
      return false;
    }
  }

  /** Closes the dialog; not while it protects, saves or checks a password, which can't be called back. */
  close(): void {
    const { dialog } = this.#state;
    if ((dialog.phase === "protect" && dialog.busy !== undefined) || (dialog.phase === "remove" && dialog.busy)) return;
    this.#closeNow();
  }

  #closeNow(): void {
    this.#turn += 1;
    this.#set({ dialog: { phase: "closed" } });
  }

  /** Shows the protection panel. */
  openPanel(): void {
    this.#set({ panelOpen: true });
    void this.refresh();
  }

  /** Step `id` changed the protection (a protect or a removal): moving past it reads it again. */
  noteProtectionStep(id: number): void {
    this.#protectionSteps.add(id);
  }

  /**
   * The edit history moved (an edit, an undo, a redo, a save): reads the protection again only
   * when it can have changed, so an ordinary edit to a file that isn't protected asks the worker
   * nothing. It can have changed when a step that changed the protection was made, undone or
   * redone, when a save ends, and on any change while the file is protected or a change of
   * protection waits for the save.
   */
  followHistory(
    history: { readonly steps: readonly { readonly id: number }[]; readonly position: number },
    saving: boolean,
  ): void {
    if (saving) {
      this.#saving = true;
      return;
    }
    const done = history.steps
      .slice(0, history.position)
      .filter((step) => this.#protectionSteps.has(step.id))
      .map((step) => step.id)
      .join(",");
    const moved = done !== this.#done;
    this.#done = done;
    const { now } = this.#state;
    const guarded = now?.info !== undefined || now?.pending !== undefined;
    const saved = this.#saving;
    this.#saving = false;
    if (moved || guarded || (saved && done !== "")) void this.refresh();
  }

  /** Hides the protection panel. */
  closePanel(): void {
    this.#set({ panelOpen: false });
  }

  #set(next: Partial<ProtectState>): void {
    this.#state = { ...this.#state, ...next };
    for (const listener of [...this.#listeners]) listener();
  }
}
