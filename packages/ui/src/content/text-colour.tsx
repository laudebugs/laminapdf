// The text colour field of Edit's inspectors: a colour button opening the text colour's sets, and
// Pick a colour… for any other.
import type { ReactNode } from "react";
import { type ColourSet, ColourSets } from "../components/colour-sets.js";
import { laterMessage } from "../later-messages.js";
import { CONTENT_COLOURS, type ContentPaint, type CustomColour, isCustomColour, TEXT_COLOUR_SETS } from "./commands.js";

/** The sets, named in the catalogue's words. */
function colourSets(): readonly ColourSet[] {
  return TEXT_COLOUR_SETS.map((set) => ({
    name: laterMessage(`content.colour.set.${set.id}`),
    colours: set.colours.map((colour) => ({ name: laterMessage(`content.colour.${colour.id}`), hex: colour.hex })),
  }));
}

/** `paint` as `#rrggbb`: a content colour's value, or the colour the person chose. */
function hexOf(paint: ContentPaint): string {
  if (isCustomColour(paint)) return paint.toLowerCase();
  const rgb = (CONTENT_COLOURS.find((c) => c.id === paint) ?? CONTENT_COLOURS[0]).rgb;
  return `#${rgb
    .map((channel) =>
      Math.round(channel * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
}

/** Props of `TextColourField`. */
export interface TextColourFieldProps {
  /** The text's colour, or `undefined` when the inspector can't read it (text the file drew). */
  value: ContentPaint | undefined;
  /** Called with the colour chosen from a set or the picker. */
  onChange: (colour: CustomColour) => void;
  isDisabled: boolean;
}

/** "Colour": the text's colour, opening the sets and the picker. */
export function TextColourField({ value, onChange, isDisabled }: TextColourFieldProps): ReactNode {
  return (
    <ColourSets
      label={laterMessage("content.colour")}
      sets={colourSets()}
      value={value === undefined ? undefined : hexOf(value)}
      onChange={(hex) => {
        if (!isDisabled && isCustomColour(hex)) onChange(hex);
      }}
      unknownLabel={laterMessage("content.colour.file")}
      pickLabel={laterMessage("content.colour.pick")}
      picker={{
        label: laterMessage("content.colour.custom"),
        dialogLabel: laterMessage("content.colour.custom.dialog"),
        hexLabel: laterMessage("content.colour.custom.hex"),
        areaLabel: laterMessage("content.colour.custom.area"),
        hueLabel: laterMessage("content.colour.custom.hue"),
      }}
      isDisabled={isDisabled}
    />
  );
}
