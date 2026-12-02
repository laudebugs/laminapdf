// A password field for the protection dialogs (Paper G06): its label above, the masked input with
// a Show toggle (a button with `aria-pressed`) inside its border, an error or a help line under it.
// The input is uncontrolled: what is typed lives in the field alone, never in React's state or
// props, and the parent reads it through `inputRef` when it needs it. Browsers and password
// managers are asked not to fill or keep it: `autocomplete="off"`, and the attributes 1Password,
// LastPass, Bitwarden and Dashlane read to leave a field alone. A browser may still offer to save
// what was typed: the page itself never does.

import { Icon } from "@laminapdf/icons/react";
import { type ReactNode, type RefObject, useId, useState } from "react";
import { ToggleButton as AriaToggleButton } from "react-aria-components";
import { laterMessage } from "../later-messages.js";

/** Props of `PasswordField`. */
export interface PasswordFieldProps {
  readonly label: string;
  /** The Show toggle's name: "Show the open password". */
  readonly showLabel: string;
  readonly inputRef: RefObject<HTMLInputElement | null>;
  /** An error under the field, marking it invalid. */
  readonly error?: string | undefined;
  /** A help line under the field, when it has no error. */
  readonly help?: string | undefined;
  /** Called on every change, so the parent can check the fields again. */
  readonly onInput?: () => void;
  /** Called on Enter. */
  readonly onEnter?: () => void;
  /** Called as the field loses the focus. */
  readonly onBlur?: () => void;
  readonly autoFocus?: boolean;
  readonly isDisabled?: boolean;
  /** The error is the answer to a press (a wrong password): announced as it appears. */
  readonly announce?: boolean;
  /** The ID of a help line drawn elsewhere (one under two fields) that describes this one too. */
  readonly describedBy?: string | undefined;
}

/** A masked password field with Show. */
export function PasswordField(props: PasswordFieldProps): ReactNode {
  const { label, showLabel, inputRef, error, help } = props;
  const [shown, setShown] = useState(false);
  const id = useId();
  const below = error === undefined ? help : error;
  return (
    <div className="paper-field paper-protect-password" data-invalid={error === undefined ? undefined : true}>
      <label className="paper-field-label" htmlFor={id}>
        {label}
      </label>
      <div className="paper-password-field" data-invalid={error === undefined ? undefined : true}>
        <input
          ref={inputRef}
          id={id}
          className="paper-password-input"
          type={shown ? "text" : "password"}
          // Nothing here is a sign-in to fill, suggest or remember ("new-password" would have a
          // browser offer to generate and save one): the file's password isn't the site's.
          autoComplete="off"
          data-1p-ignore=""
          data-lpignore="true"
          data-bwignore=""
          data-form-type="other"
          autoCapitalize="off"
          autoCorrect="off"
          spellCheck={false}
          disabled={props.isDisabled}
          // biome-ignore lint/a11y/noAutofocus: the board puts the focus here, as the dialog opens
          autoFocus={props.autoFocus}
          aria-invalid={error === undefined ? undefined : true}
          aria-describedby={
            [below === undefined ? undefined : `${id}-below`, props.describedBy].filter(Boolean).join(" ") || undefined
          }
          onInput={props.onInput}
          onBlur={props.onBlur}
          onKeyDown={(event) => {
            if (event.key === "Enter") props.onEnter?.();
          }}
        />
        <AriaToggleButton className="paper-password-show" aria-label={showLabel} isSelected={shown} onChange={setShown}>
          {laterMessage("protect.show")}
        </AriaToggleButton>
      </div>
      {error === undefined ? (
        help === undefined ? null : (
          <p id={`${id}-below`} className="paper-password-help">
            {help}
          </p>
        )
      ) : (
        <p id={`${id}-below`} className="paper-password-error" role={props.announce === true ? "alert" : undefined}>
          <Icon name="warning" size={16} />
          {error}
        </p>
      )}
    </div>
  );
}

/** Empties the fields `refs` point at: a dialog closing leaves nothing typed behind. */
export function emptyFields(refs: readonly RefObject<HTMLInputElement | null>[]): void {
  for (const ref of refs) if (ref.current !== null) ref.current.value = "";
}
