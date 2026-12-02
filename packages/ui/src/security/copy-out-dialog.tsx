// The permissions password a page copy needs: a file opened with an open password whose
// limits forbid copying its pages can't give them to another document until its permissions
// password is given (`owner-password-required`). Insert from a file, Replace, Merge, Split and
// Extract ask for it here, name the file, and say when it doesn't match. The password lives in
// the field only, emptied when the dialog closes; the app checks it and keeps nothing.

import { type ReactNode, useEffect, useRef, useState } from "react";
import { Button } from "../components/button.js";
import { laterMessage } from "../later-messages.js";
import { Dialog } from "../overlays/dialog.js";
import { emptyFields, PasswordField } from "./password-field.js";

/** The question: which file's limits stop the copy, and whether the last password didn't match. */
export interface CopyOutAsk {
  readonly name: string;
  readonly wrong: boolean;
}

/** Props of `CopyOutDialog`. */
export interface CopyOutDialogProps {
  /** The question; undefined while none is asked. */
  readonly ask: CopyOutAsk | undefined;
  /** The password typed, or undefined when the person cancelled. */
  readonly onAnswer: (password: string | undefined) => void;
}

/** Asks for a file's permissions password before its pages are copied. */
export function CopyOutDialog({ ask, onAnswer }: CopyOutDialogProps): ReactNode {
  const field = useRef<HTMLInputElement>(null);
  const isOpen = ask !== undefined;
  // Copy pages with the field empty: says so under it, rather than doing nothing.
  const [empty, setEmpty] = useState(false);
  useEffect(() => {
    if (!isOpen) emptyFields([field]);
    setEmpty(false);
  }, [isOpen]);
  useEffect(() => () => emptyFields([field]), []);
  useEffect(() => {
    if (ask?.wrong !== true) return;
    setEmpty(false);
    field.current?.focus();
    field.current?.select();
  }, [ask]);
  const answer = () => {
    const typed = field.current?.value ?? "";
    setEmpty(typed === "");
    if (typed !== "") onAnswer(typed);
    else field.current?.focus();
  };
  const error = empty ? laterMessage("copyOut.empty") : ask?.wrong === true ? laterMessage("copyOut.wrong") : undefined;
  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!open) onAnswer(undefined);
      }}
      title={laterMessage("copyOut.title")}
      {...(ask === undefined ? {} : { description: laterMessage("copyOut.why", { name: ask.name }) })}
      closeLabel={laterMessage("protect.close")}
      actions={
        <>
          <Button onPress={() => onAnswer(undefined)}>{laterMessage("copyOut.cancel")}</Button>
          <Button variant="primary" onPress={answer}>
            {laterMessage("copyOut.go")}
          </Button>
        </>
      }
    >
      <PasswordField
        label={laterMessage("copyOut.field")}
        showLabel={laterMessage("protect.show.permissions")}
        inputRef={field}
        error={error}
        announce
        onEnter={answer}
        autoFocus
      />
    </Dialog>
  );
}
