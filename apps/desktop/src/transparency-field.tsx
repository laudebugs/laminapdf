// Settings › Appearance and accessibility › Transparency, on macOS only (transparency.ts). The
// words stay in the desktop app, as Graphics' do.

import { Radio, RadioGroup } from "@laminapdf/ui";
import type { ReactNode } from "react";
import { type MaterialTransparency, TRANSPARENCIES, type Transparency } from "./transparency.ts";

const WORDS = {
  label: "Transparency",
  system: "Match this device",
  on: "On",
  off: "Off",
  help: "The tab strip, the top bar and the side rail let your desktop show through.",
  "following.reduced": "Reduce transparency is on in macOS, so the bars are solid.",
  "following.full": "Reduce transparency is off in macOS, so your desktop shows through the bars.",
} as const;

/** Props of {@link TransparencyField}. */
export interface TransparencyFieldProps {
  /** The saved choice. */
  readonly value: Transparency;
  /** What macOS's Reduce transparency says, for "Match this device" to tell. */
  readonly system: MaterialTransparency;
  /** Called with the new choice. */
  readonly onChange: (transparency: Transparency) => void;
}

/** Settings' Transparency choice: macOS's Reduce transparency, or translucent or solid whatever it says. */
export function TransparencyField({ value, system, onChange }: TransparencyFieldProps): ReactNode {
  const following = system === "reduced" ? WORDS["following.reduced"] : WORDS["following.full"];
  return (
    <RadioGroup
      label={WORDS.label}
      value={value}
      description={value === "system" ? `${WORDS.help} ${following}` : WORDS.help}
      onChange={(choice) => onChange(choice as Transparency)}
    >
      {TRANSPARENCIES.map((choice) => (
        <Radio key={choice} value={choice}>
          {WORDS[choice]}
        </Radio>
      ))}
    </RadioGroup>
  );
}
