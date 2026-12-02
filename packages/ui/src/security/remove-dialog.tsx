// Remove protection (Paper G06-remove-security): a summary of how the file is protected (Encryption,
// To open, Limits, Information), why the permissions password is needed, its field (only when the
// file was opened with the open password and that password doesn't allow everything), the rewrite
// note, then Change passwords or limits… (Protect, pre-filled), Cancel and Remove protection. A
// wrong permissions password shows "That password doesn't match" under the field and changes
// nothing. The password lives in its field only, emptied when the dialog closes.
//
// The same summary and field serve two siblings: Change protection (Protect document… on a file
// whose limits bind whoever opened it), whose one action asks for the permissions password and
// then opens Protect; and Enter the permissions password, which only lifts the limits while the
// file is open.

import { type ReactNode, useEffect, useRef } from "react";
import { Button } from "../components/button.js";
import { Notice } from "../components/notice.js";
import { laterMessage } from "../later-messages.js";
import { Dialog } from "../overlays/dialog.js";
import { emptyFields, PasswordField } from "./password-field.js";
import { needsPermissionsPassword, summaryFacts } from "./protect.js";
import type { RemovePhase } from "./protect-flow.js";

/** Props of `RemoveProtectionDialog`. */
export interface RemoveProtectionDialogProps {
  /** The dialog's state; undefined while it is closed. */
  readonly state: RemovePhase | undefined;
  /** Remove protection, with what the field holds ("" when it doesn't show). */
  readonly onRemove: (password: string) => void;
  /** Change passwords or limits…, with what the field holds. */
  readonly onChange: (password: string) => void;
  /** Lift the limits (Enter the permissions password), with what the field holds. */
  readonly onPermit: (password: string) => void;
  /** Cancel, Close, Escape or the scrim. */
  readonly onClose: () => void;
}

/** Why the dialog asks what it asks: the field, or why it needs none. */
function whyText(state: RemovePhase): string {
  if (state.purpose === "permit") return laterMessage("permit.why");
  if (state.field) {
    // A file that opens without a password but sets limits wasn't opened with any password.
    const how = state.needsPassword ? "user" : "limits";
    return laterMessage(state.purpose === "change" ? `change.why.${how}` : `remove.why.${how}`);
  }
  if (state.given) return laterMessage("remove.why.given");
  if (state.info.openedWith === "owner" || needsPermissionsPassword(state.info))
    return laterMessage("remove.why.owner");
  return laterMessage("remove.why.open");
}

/** The dialog's title and primary action, by what it is for. */
function wordsOf(state: RemovePhase | undefined) {
  if (state?.purpose === "permit") return { title: laterMessage("permit.title"), go: laterMessage("permit.go") };
  if (state?.purpose === "change") return { title: laterMessage("change.title"), go: laterMessage("change.go") };
  return { title: laterMessage("remove.title"), go: laterMessage("remove.go") };
}

/** Change passwords or limits… (Remove protection's only), Cancel, and the primary action; none while it checks. */
function Actions(props: {
  readonly state: RemovePhase;
  readonly go: string;
  readonly onGo: () => void;
  readonly onChange: () => void;
  readonly onClose: () => void;
}): ReactNode {
  const { state } = props;
  return (
    <>
      {state.purpose === "remove" ? (
        <span className="paper-protect-start">
          <Button isDisabled={state.busy} onPress={props.onChange}>
            {laterMessage("remove.change")}
          </Button>
        </span>
      ) : null}
      <Button isDisabled={state.busy} onPress={props.onClose}>
        {laterMessage("protect.cancel")}
      </Button>
      <Button variant="primary" isPending={state.busy} onPress={props.onGo}>
        {state.busy ? laterMessage("remove.go.busy") : props.go}
      </Button>
    </>
  );
}

/** The dialog. */
export function RemoveProtectionDialog(props: RemoveProtectionDialogProps): ReactNode {
  const { state, onClose } = props;
  const field = useRef<HTMLInputElement>(null);
  const isOpen = state !== undefined;
  useEffect(() => {
    if (!isOpen) emptyFields([field]);
  }, [isOpen]);
  useEffect(() => () => emptyFields([field]), []);
  // A wrong password: the field keeps focus with what was typed selected, to type it again.
  useEffect(() => {
    if (state?.wrong !== "wrong") return;
    field.current?.focus();
    field.current?.select();
  }, [state?.wrong]);
  const typed = () => field.current?.value ?? "";
  const words = wordsOf(state);
  const go = () => {
    if (state?.purpose === "permit") props.onPermit(typed());
    else if (state?.purpose === "change") props.onChange(typed());
    else props.onRemove(typed());
  };
  const wrong =
    state?.wrong === "wrong"
      ? laterMessage("remove.wrong")
      : state?.wrong === "empty"
        ? laterMessage("remove.empty")
        : undefined;
  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={words.title}
      {...(state === undefined ? {} : { description: whyText(state) })}
      closeLabel={laterMessage("protect.close")}
      size="form"
      actions={
        state === undefined ? null : (
          <Actions state={state} go={words.go} onGo={go} onChange={() => props.onChange(typed())} onClose={onClose} />
        )
      }
    >
      {state === undefined ? null : (
        <div className="paper-protect">
          <dl className="paper-protect-summary">
            {summaryFacts(state.info, state.needsPassword).map((fact) => (
              <div key={fact.label}>
                <dt>{fact.label}</dt>
                <dd>{fact.value}</dd>
              </div>
            ))}
          </dl>
          {state.field ? (
            <PasswordField
              label={laterMessage("remove.field")}
              showLabel={laterMessage("protect.show.permissions")}
              inputRef={field}
              error={wrong}
              announce
              onEnter={go}
              autoFocus
              isDisabled={state.busy}
            />
          ) : null}
          {state.purpose === "remove" ? <p className="paper-protect-note">{laterMessage("remove.note")}</p> : null}
          {state.error === undefined ? null : (
            <div role="alert">
              <Notice tone="danger" title={state.error} />
            </div>
          )}
        </div>
      )}
    </Dialog>
  );
}
