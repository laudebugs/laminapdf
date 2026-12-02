// Remove protection (Paper G06-remove-security): a summary of how the file is protected (Encryption,
// To open, Limits, Information), why the permissions password is needed, its field (only when the
// file was opened with the open password and that password doesn't allow everything), the rewrite
// note, then Change passwords or limits… (Protect, pre-filled), Cancel and Remove protection. A
// wrong permissions password shows "That password doesn't match" under the field and changes
// nothing. The password lives in its field only, emptied when the dialog closes.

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
  /** Cancel, Close, Escape or the scrim. */
  readonly onClose: () => void;
}

/** Why the dialog asks what it asks: the field, or why it needs none. */
function whyText(state: RemovePhase): string {
  if (state.field) return laterMessage("remove.why.user");
  if (state.info.openedWith === "owner" || needsPermissionsPassword(state.info))
    return laterMessage("remove.why.owner");
  return laterMessage("remove.why.open");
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
      title={laterMessage("remove.title")}
      {...(state === undefined ? {} : { description: whyText(state) })}
      closeLabel={laterMessage("protect.close")}
      size="form"
      actions={
        state === undefined ? null : (
          <>
            <span className="paper-protect-start">
              <Button isDisabled={state.busy} onPress={() => props.onChange(typed())}>
                {laterMessage("remove.change")}
              </Button>
            </span>
            <Button onPress={onClose}>{laterMessage("protect.cancel")}</Button>
            <Button variant="primary" isPending={state.busy} onPress={() => props.onRemove(typed())}>
              {laterMessage(state.busy ? "remove.go.busy" : "remove.go")}
            </Button>
          </>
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
              purpose="existing"
              onEnter={() => props.onRemove(typed())}
              autoFocus
              isDisabled={state.busy}
            />
          ) : null}
          <p className="paper-protect-note">{laterMessage("remove.note")}</p>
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
