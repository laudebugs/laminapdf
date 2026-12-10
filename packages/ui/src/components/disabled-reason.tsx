// Why a control is off, said to assistive technology: a visually hidden note the control is
// described by. React Aria passes `aria-describedby` through to its buttons, where it drops
// `aria-description`, and a tooltip never opens on a disabled button.

import { type ReactNode, useId } from "react";

/** What a control off for `reason` takes: its description link, and the note to render beside it. */
export interface DisabledReason {
  /** Spread on the control. Empty while it is on. */
  readonly describedBy: { readonly "aria-describedby"?: string };
  /** The hidden note, to render next to the control; null while it is on. */
  readonly note: ReactNode;
}

/** The description of a control that is off for `reason`; nothing while `reason` is undefined. */
export function useDisabledReason(reason: string | undefined): DisabledReason {
  const id = useId();
  if (reason === undefined) return { describedBy: {}, note: null };
  return {
    describedBy: { "aria-describedby": id },
    note: (
      <span id={id} className="paper-visually-hidden">
        {reason}
      </span>
    ),
  };
}
