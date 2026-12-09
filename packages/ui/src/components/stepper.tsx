// A toolbar stepper: Previous and Next as 26 px icon buttons, each its command's view, then where
// the stepping has got to ("Field 3 of 12"). A disabled button is described by its command's
// reason, or the reason the stepper gives for being off as a whole: React Aria passes
// `aria-describedby` through, where it drops `aria-description`.

import { type ReactNode, useId } from "react";
import type { CommandView } from "../commands/react.js";
import { IconButton } from "./button.js";

/** A place in a sequence, for a stepper: the current item's number, from 1, and how many there are. */
export interface StepperPlace {
  /** The current item's number, from 1; undefined while none is current. */
  readonly number: number | undefined;
  readonly total: number;
}

/** Props of `Stepper`. */
export interface StepperProps {
  /** The group's accessible name ("Fields"). */
  readonly label: string;
  readonly previous: CommandView;
  readonly next: CommandView;
  /** What the stepper says after its buttons; nothing when left out. */
  readonly text?: string | undefined;
  /** Why both buttons are off whatever their commands say ("No form fields"). */
  readonly offReason?: string | undefined;
}

/** One of the two buttons: off, with the reason, when its command can't run or the stepper is off. */
function StepButton({
  view,
  icon,
  offReason,
}: {
  view: CommandView;
  icon: "chevron-up" | "chevron-down";
  offReason: string | undefined;
}): ReactNode {
  const { availability } = view;
  const reason = offReason ?? (availability.state === "disabled" ? availability.reason : undefined);
  const reasonId = useId();
  return (
    <>
      <IconButton
        icon={icon}
        size={26}
        label={view.title}
        isDisabled={reason !== undefined}
        {...(reason === undefined ? {} : { "aria-describedby": reasonId })}
        onPress={() => view.run()}
      />
      {reason === undefined ? null : (
        <span id={reasonId} className="paper-visually-hidden">
          {reason}
        </span>
      )}
    </>
  );
}

/** Previous and Next, then the place text; out of view while either command is hidden. */
export function Stepper({ label, previous, next, text, offReason }: StepperProps): ReactNode {
  if (previous.availability.state === "hidden" || next.availability.state === "hidden") return null;
  return (
    // biome-ignore lint/a11y/useSemanticElements: a toolbar group of buttons; <fieldset> holds form controls.
    <div className="paper-stepper" role="group" aria-label={label}>
      <StepButton view={previous} icon="chevron-up" offReason={offReason} />
      <StepButton view={next} icon="chevron-down" offReason={offReason} />
      {text === undefined ? null : (
        <span className="paper-stepper-place" aria-live="polite">
          {text}
        </span>
      )}
    </div>
  );
}
