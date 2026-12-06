// Colour swatches (§7.12): round buttons named by colour, pressed while chosen. Colours are tokens
// only, so a swatch can't show a colour the design language doesn't name.

import type { TokenName } from "@laminapdf/tokens";
import { type CSSProperties, type ReactNode, useState } from "react";
import {
  Button,
  type Color,
  ColorArea,
  ColorField,
  ColorSlider,
  ColorThumb,
  Input,
  parseColor,
  SliderTrack,
  ToggleButton,
} from "react-aria-components";
import { Popover, PopoverTrigger } from "../overlays/popover.js";
import { chooseOnPress, PressedGroup } from "./pressed-group.js";

/** One swatch: its id, its accessible name and the token it shows. */
export interface Swatch<Id extends string> {
  /** The id `onChange` receives. */
  id: Id;
  /** The colour's name ("Yellow"): the button's accessible name. */
  label: string;
  /** The colour, as a token: `annotation-yellow`, `content-line-red`. */
  color: TokenName;
}

/** A last "Custom…" swatch that opens a colour picker, for a colour the palette lacks. */
export interface CustomSwatch {
  /** The swatch's accessible name ("Custom…"). */
  label: string;
  /** The picker's name ("Custom colour"). */
  dialogLabel: string;
  /** The hex field's name ("Hex value"). */
  hexLabel: string;
  /** The chosen custom colour as `#rrggbb`, or `undefined` while a palette swatch is chosen. */
  value: string | undefined;
  /** Called with `#rrggbb` when a drag in the picker ends or a hex value is entered. */
  onChange: (hex: string) => void;
}

/** Props of `SwatchGroup`. */
export interface SwatchGroupProps<Id extends string> {
  /** The swatches, in order. */
  swatches: readonly Swatch<Id>[];
  /** The chosen swatch, or `undefined` while a custom colour is chosen. */
  value: Id | undefined;
  /** Called with a swatch when the user chooses it. */
  onChange: (id: Id) => void;
  /** The visible label before the row ("Colour"), which also names the group. */
  label: string;
  /** 24 px in a secondary toolbar (the default), 28 px in the inspector. On touch, 26 px in a 44 px target. */
  size?: 24 | 28;
  /** Whether the swatches can't be chosen. */
  isDisabled?: boolean;
  /** A "Custom…" swatch after the others. */
  custom?: CustomSwatch;
}

/** A row of colour swatches; the chosen one has a 2 px ring in the text colour. */
export function SwatchGroup<Id extends string>({
  swatches,
  value,
  onChange,
  label,
  size = 24,
  isDisabled = false,
  custom,
}: SwatchGroupProps<Id>): ReactNode {
  return (
    <PressedGroup label={label} className="paper-swatch-group" data-size={size}>
      <span className="paper-swatch-group-label" aria-hidden="true">
        {label}
      </span>
      {swatches.map((swatch) => (
        <ToggleButton
          key={swatch.id}
          aria-label={swatch.label}
          className="paper-swatch"
          isSelected={swatch.id === value}
          isDisabled={isDisabled}
          onChange={chooseOnPress(swatch.id, onChange)}
          style={{ "--swatch": `var(--paper-${swatch.color})` } as CSSProperties}
        >
          <span className="paper-swatch-dot" />
        </ToggleButton>
      ))}
      {custom === undefined ? null : <CustomSwatchButton custom={custom} isDisabled={isDisabled} />}
    </PressedGroup>
  );
}

/** The "Custom…" swatch and the picker it opens: a colour area, a hue slider and a hex field. */
function CustomSwatchButton({ custom, isDisabled }: { custom: CustomSwatch; isDisabled: boolean }): ReactNode {
  return (
    <PopoverTrigger>
      <Button
        aria-label={custom.label}
        className="paper-swatch"
        data-custom=""
        data-empty={custom.value === undefined ? "" : undefined}
        data-selected={custom.value === undefined ? undefined : ""}
        isDisabled={isDisabled}
        style={{ "--swatch": custom.value ?? "transparent" } as CSSProperties}
      >
        <span className="paper-swatch-dot" />
      </Button>
      <Popover aria-label={custom.dialogLabel} placement="bottom start">
        <CustomPicker custom={custom} />
      </Popover>
    </PopoverTrigger>
  );
}

/** The picker's controls. It keeps the colour while it is open and tells the caller only once a
 *  drag ends or a value is entered, so choosing a colour is one change and one undo step. */
function CustomPicker({ custom }: { custom: CustomSwatch }): ReactNode {
  const [colour, setColour] = useState<Color>(() => parseColor(custom.value ?? "#262421").toFormat("hsb"));
  const commit = (next: Color) => custom.onChange(next.toString("hex"));
  return (
    <div className="paper-colour-picker">
      <ColorArea
        className="paper-colour-area"
        aria-label={custom.dialogLabel}
        colorSpace="hsb"
        xChannel="saturation"
        yChannel="brightness"
        value={colour}
        onChange={setColour}
        onChangeEnd={commit}
      >
        <ColorThumb className="paper-colour-thumb" />
      </ColorArea>
      <ColorSlider
        className="paper-colour-slider"
        aria-label={custom.dialogLabel}
        colorSpace="hsb"
        channel="hue"
        value={colour}
        onChange={setColour}
        onChangeEnd={commit}
      >
        <SliderTrack className="paper-colour-track">
          <ColorThumb className="paper-colour-thumb" />
        </SliderTrack>
      </ColorSlider>
      <ColorField
        className="paper-colour-hex"
        aria-label={custom.hexLabel}
        value={colour}
        onChange={(next) => {
          if (next === null) return;
          setColour(next.toFormat("hsb"));
          commit(next);
        }}
      >
        <Input className="paper-input" />
      </ColorField>
    </div>
  );
}
