// The text colour field of Edit's inspectors: a colour button opening the text colour's sets, and
// Pick a colour… for any other.
import type { ReactNode } from "react";
import { type ColourSet, ColourSetsField } from "../components/colour-sets.js";
import { laterMessage } from "../later-messages.js";
import {
  CONTENT_COLOURS,
  type ContentColour,
  type ContentPaint,
  type CustomColour,
  hexOfRgb,
  isCustomColour,
  TEXT_COLOUR_SETS,
} from "./commands.js";

/** Each content colour's value, by its id. */
const CONTENT_RGB = Object.fromEntries(CONTENT_COLOURS.map((c) => [c.id, c.rgb])) as Record<
  ContentColour,
  (typeof CONTENT_COLOURS)[number]["rgb"]
>;

/** The sets, named in the catalogue's words. */
function colourSets(): readonly ColourSet[] {
  return TEXT_COLOUR_SETS.map((set) => ({
    name: laterMessage(`content.colour.set.${set.id}`),
    colours: set.colours.map((colour) => ({ name: laterMessage(`content.colour.${colour.id}`), hex: colour.hex })),
  }));
}

/** `paint` as `#rrggbb`: a content colour's value, or the colour the person chose. */
function hexOf(paint: ContentPaint): string {
  return isCustomColour(paint) ? paint : hexOfRgb(CONTENT_RGB[paint]);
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
    <ColourSetsField
      label={laterMessage("content.colour")}
      sets={colourSets()}
      value={value === undefined ? undefined : hexOf(value)}
      onChange={(hex) => {
        // Set colours and picked ones alike come as `#rrggbb`; the check narrows it to a CustomColour.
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
