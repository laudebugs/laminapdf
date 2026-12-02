// Protect document (Paper G06-protect), the Password tab: Require a password to open with the
// open password typed twice, Limit printing, copying and editing with the permissions password,
// the Printing select and the allowed actions, the honest note that the limits are requests (and
// that screen readers always read the text), and Also encrypt the title, author and other
// document information. A signed file's notice names each signature the rewrite removes, with
// Save a protected copy…, which leaves the signed original as it is; a PDF/A file's notice says
// the claim goes. The passwords live in their fields only: the dialog reads them when it checks
// them or protects, and empties the fields when it closes. On a phone, Dialog makes it a sheet at
// the large detent.

import { type ReactNode, useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { Button } from "../components/button.js";
import { Checkbox } from "../components/choice.js";
import { Select } from "../components/field.js";
import { Notice } from "../components/notice.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import { Dialog } from "../overlays/dialog.js";
import { emptyFields, PasswordField } from "./password-field.js";
import {
  canProtect,
  PRINTING_CHOICES,
  type PrintingChoice,
  type ProtectChoices,
  type ProtectPasswords,
  type ProtectProblems,
  protectProblems,
  signaturesText,
} from "./protect.js";
import type { ProtectPhase } from "./protect-flow.js";

/** Props of `ProtectDialog`. */
export interface ProtectDialogProps {
  /** The dialog's state; undefined while it is closed. */
  readonly state: ProtectPhase | undefined;
  /** A choice changed. */
  readonly onChoose: (next: Partial<ProtectChoices>) => void;
  /** Protect and save (`copy` false) or Save a protected copy…, with what the fields hold. */
  readonly onProtect: (passwords: ProtectPasswords, copy: boolean) => void;
  /** Cancel, Close, Escape or the scrim. */
  readonly onClose: () => void;
}

/**
 * The words of each field's problem, once the person tried to protect; a mismatch also once the
 * second password is typed out (as long as the first, or left).
 */
function problemWords(problems: ProtectProblems, tried: boolean, againDone: boolean) {
  return {
    open: tried && problems.open !== undefined ? laterMessage("protect.problem.open") : undefined,
    again: (tried || againDone) && problems.again !== undefined ? laterMessage("protect.problem.again") : undefined,
    permissions:
      problems.permissions === "same" || (tried && problems.permissions === "empty")
        ? laterMessage(problems.permissions === "same" ? "protect.problem.same" : "protect.problem.permissions")
        : undefined,
    nothing: tried && problems.nothing === true ? laterMessage("protect.problem.nothing") : undefined,
  };
}

/** The primary button's words: what pressing it does to this file. */
function goLabel(state: ProtectPhase): string {
  if (state.busy === "protect") return laterMessage("protect.go.busy");
  const count = state.signatures.length;
  if (count > 0 && state.pdfa) return laterMessage(count === 1 ? "protect.go.signedPdfa" : "protect.go.signedManyPdfa");
  if (count > 0) return laterMessage(count === 1 ? "protect.go.signed" : "protect.go.signedMany");
  return laterMessage(state.pdfa ? "protect.go.pdfa" : "protect.go");
}

/** The signed-file notice (a note, so the dialog opening doesn't announce it twice), naming each signature. */
function SignedNotice({ signatures }: { readonly signatures: ProtectPhase["signatures"] }): ReactNode {
  const count = signatures.length;
  if (count === 0) return null;
  return (
    <Notice
      tone="warning"
      role="note"
      title={laterCountMessage(count, { one: "protect.signed.title", many: "protect.signed.title.many" })}
    >
      {laterMessage(count === 1 ? "protect.signed" : "protect.signed.many", { names: signaturesText(signatures) })}
    </Notice>
  );
}

/** Limit printing, copying and editing's controls, under its checkbox while it is ticked. */
function Limits(props: {
  readonly choices: ProtectChoices;
  readonly onChoose: (next: Partial<ProtectChoices>) => void;
  readonly field: ReactNode;
}): ReactNode {
  const { choices, onChoose } = props;
  const fillNote = useId();
  return (
    <div className="paper-protect-group">
      {props.field}
      <Select<PrintingChoice>
        label={laterMessage("protect.printing")}
        value={choices.printing}
        onChange={(printing) => onChoose({ printing })}
        options={PRINTING_CHOICES.map((value) => ({ value, label: laterMessage(`protect.printing.${value}`) }))}
      />
      <fieldset className="paper-protect-allowed">
        <legend className="paper-field-label">{laterMessage("protect.allowed")}</legend>
        <Checkbox isSelected={choices.copy} onChange={(copy) => onChoose({ copy })}>
          {laterMessage("protect.allow.copy")}
        </Checkbox>
        <Checkbox isSelected={choices.comment} onChange={(comment) => onChoose({ comment })}>
          {laterMessage("protect.allow.comment")}
        </Checkbox>
        {/* Adding comments lets people fill in forms too (bit 6): ticked and fixed while it is. */}
        <Checkbox
          isSelected={choices.fillForms}
          isDisabled={choices.comment}
          onChange={(fillForms) => onChoose({ fillForms })}
          {...(choices.comment ? { "aria-describedby": fillNote } : {})}
        >
          {laterMessage("protect.allow.fillForms")}
        </Checkbox>
        {choices.comment ? (
          <p id={fillNote} className="paper-protect-note">
            {laterMessage("protect.allow.fillNote")}
          </p>
        ) : null}
        <Checkbox isSelected={choices.assemble} onChange={(assemble) => onChoose({ assemble })}>
          {laterMessage("protect.allow.assemble")}
        </Checkbox>
      </fieldset>
      <p className="paper-protect-note">{laterMessage("protect.limitsNote")}</p>
    </div>
  );
}

/** The fields' checks, held as booleans and a count: never what was typed. */
function useChecks(choices: ProtectChoices | undefined) {
  const open = useRef<HTMLInputElement>(null);
  const again = useRef<HTMLInputElement>(null);
  const permissions = useRef<HTMLInputElement>(null);
  const read = (): ProtectPasswords => ({
    open: open.current?.value ?? "",
    again: again.current?.value ?? "",
    permissions: permissions.current?.value ?? "",
  });
  const [problems, setProblems] = useState<ProtectProblems>({});
  // Whether Type it again is typed out: as long as the open password, or left. A count, never
  // what was typed, and the count isn't shown.
  const [againDone, setAgainDone] = useState(false);
  const [againLeft, setAgainLeft] = useState(false);
  const check = () => {
    if (choices === undefined) return;
    const typed = read();
    setProblems(protectProblems(choices, typed));
    setAgainDone(typed.again !== "" && typed.again.length >= typed.open.length);
  };
  /** Type it again lost the focus with something typed: a mismatch shows from now on. */
  const leftAgain = () => setAgainLeft((again.current?.value ?? "") !== "");
  /** Puts the focus in the first field with a problem, after a press that found some. */
  const focusFirst = (found: ProtectProblems) => {
    const first =
      found.open !== undefined
        ? open
        : found.again !== undefined
          ? again
          : found.permissions !== undefined
            ? permissions
            : undefined;
    first?.current?.focus();
  };
  // One object for the dialog's life: the effect that empties the fields on unmount runs once.
  const refs = useMemo(() => ({ open, again, permissions }), []);
  const reset = useCallback(() => {
    setAgainDone(false);
    setAgainLeft(false);
  }, []);
  return { refs, read, problems, againDone: againDone || againLeft, check, leftAgain, focusFirst, reset };
}

/** The fields' checks and what each field's problem is, as the dialog shows them. */
type Checks = ReturnType<typeof useChecks>;

/** The open password, typed twice, with the help line under both. */
function OpenPasswords(props: {
  readonly checks: Checks;
  readonly error: { readonly open: string | undefined; readonly again: string | undefined };
  readonly busy: boolean;
  readonly onEnter: () => void;
}): ReactNode {
  const { checks, error, busy, onEnter } = props;
  const helpId = useId();
  // Errors appear as the answer to a press or to typing out the second password: announced.
  return (
    <div className="paper-protect-group paper-protect-pair">
      <PasswordField
        label={laterMessage("protect.open")}
        showLabel={laterMessage("protect.show.open")}
        inputRef={checks.refs.open}
        error={error.open}
        announce
        describedBy={helpId}
        onInput={checks.check}
        onEnter={onEnter}
        autoFocus
        isDisabled={busy}
      />
      <PasswordField
        label={laterMessage("protect.again")}
        showLabel={laterMessage("protect.show.again")}
        inputRef={checks.refs.again}
        error={error.again}
        announce
        onInput={checks.check}
        onBlur={checks.leftAgain}
        onEnter={onEnter}
        isDisabled={busy}
      />
      <p id={helpId} className="paper-password-help paper-protect-pair-help">
        {laterMessage("protect.openHelp")}
      </p>
    </div>
  );
}

/** What follows the choices: a problem with all of them, the signed-file and PDF/A notices, and a failed try. */
function Notices({
  state,
  nothing,
}: {
  readonly state: ProtectPhase;
  readonly nothing: string | undefined;
}): ReactNode {
  return (
    <>
      {nothing === undefined ? null : (
        <p className="paper-password-error" role="alert">
          {nothing}
        </p>
      )}
      <SignedNotice signatures={state.signatures} />
      {state.pdfa ? (
        <Notice tone="warning" role="note" title={laterMessage("protect.pdfa.title")}>
          {laterMessage("protect.pdfa")}
        </Notice>
      ) : null}
      {state.error === undefined ? null : (
        <div role="alert">
          <Notice tone="danger" title={laterMessage("protect.failed", { reason: state.error })} />
        </div>
      )}
    </>
  );
}

/** The Password tab: the two kinds of password with their choices, then the information's. */
function PasswordTab(props: {
  readonly state: ProtectPhase;
  readonly checks: Checks;
  readonly words: ReturnType<typeof problemWords>;
  readonly onChoose: (next: Partial<ProtectChoices>) => void;
  readonly onEnter: () => void;
}): ReactNode {
  const { state, checks, words, onChoose, onEnter } = props;
  const { choices } = state;
  const busy = state.busy !== undefined;
  return (
    <div className="paper-protect">
      <Checkbox isSelected={choices.requireOpen} onChange={(requireOpen) => onChoose({ requireOpen })}>
        {laterMessage("protect.requireOpen")}
      </Checkbox>
      {choices.requireOpen ? <OpenPasswords checks={checks} error={words} busy={busy} onEnter={onEnter} /> : null}
      <Checkbox isSelected={choices.limit} onChange={(limit) => onChoose({ limit })}>
        {laterMessage("protect.limit")}
      </Checkbox>
      {choices.limit ? (
        <Limits
          choices={choices}
          onChoose={onChoose}
          field={
            <PasswordField
              label={laterMessage("protect.permissions")}
              showLabel={laterMessage("protect.show.permissions")}
              inputRef={checks.refs.permissions}
              error={words.permissions}
              announce
              onInput={checks.check}
              onEnter={onEnter}
              autoFocus={!choices.requireOpen}
              isDisabled={busy}
            />
          }
        />
      ) : null}
      <Checkbox isSelected={choices.encryptMetadata} onChange={(encryptMetadata) => onChoose({ encryptMetadata })}>
        {laterMessage("protect.metadata")}
      </Checkbox>
      <Notices state={state} nothing={words.nothing} />
    </div>
  );
}

/** The dialog. */
export function ProtectDialog(props: ProtectDialogProps): ReactNode {
  const { state, onChoose, onClose } = props;
  const isOpen = state !== undefined;
  const choices = state?.choices;
  const checks = useChecks(choices);
  const { refs, reset } = checks;
  const [tried, setTried] = useState(false);
  // The choices changed (a box ticked): the fields are checked against them again.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the choices change
  useEffect(() => checks.check(), [choices]);
  // Closed: what was typed goes, and the next opening starts untried.
  useEffect(() => {
    if (isOpen) return;
    emptyFields([refs.open, refs.again, refs.permissions]);
    setTried(false);
    reset();
  }, [isOpen, refs, reset]);
  // Unmounted (the document closed): what was typed goes too.
  useEffect(() => () => emptyFields([refs.open, refs.again, refs.permissions]), [refs]);
  const go = (copy: boolean) => {
    if (state === undefined) return;
    setTried(true);
    const typed = checks.read();
    const found = protectProblems(state.choices, typed);
    if (!canProtect(found)) {
      checks.check();
      checks.focusFirst(found);
      return;
    }
    props.onProtect(typed, copy);
  };
  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={laterMessage(state?.change === true ? "protect.title.change" : "protect.title")}
      description={laterMessage(
        choices !== undefined && !choices.requireOpen && choices.limit
          ? "protect.description.limits"
          : "protect.description",
      )}
      closeLabel={laterMessage("protect.close")}
      size="form"
      actions={
        state === undefined ? null : (
          <Actions state={state} busy={state.busy !== undefined} onGo={go} onClose={onClose} />
        )
      }
    >
      {state === undefined ? null : (
        <PasswordTab
          state={state}
          checks={checks}
          words={problemWords(checks.problems, tried, checks.againDone)}
          onChoose={onChoose}
          onEnter={() => go(false)}
        />
      )}
    </Dialog>
  );
}

/** Save a protected copy… (a signed file only), Cancel, and the button that protects and saves. */
function Actions(props: {
  readonly state: ProtectPhase;
  readonly busy: boolean;
  readonly onGo: (copy: boolean) => void;
  readonly onClose: () => void;
}): ReactNode {
  const { state, busy } = props;
  const signed = state.signatures.length > 0;
  return (
    <>
      {signed ? (
        <span className="paper-protect-start">
          <Button isDisabled={busy} onPress={() => props.onGo(true)}>
            {laterMessage("protect.copy")}
          </Button>
        </span>
      ) : null}
      {/* A protect and save can't be called back once it runs: Cancel waits for it. */}
      <Button isDisabled={busy} onPress={props.onClose}>
        {laterMessage("protect.cancel")}
      </Button>
      <Button
        variant={signed ? "danger-filled" : "primary"}
        isPending={state.busy === "protect"}
        isDisabled={busy && state.busy !== "protect"}
        onPress={() => props.onGo(false)}
      >
        {goLabel(state)}
      </Button>
    </>
  );
}
