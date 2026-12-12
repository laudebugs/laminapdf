// A colour field that shows the colour in use and opens sets of colours to choose from, with a
// picker for any other (design language §7.12): the text colour in Edit's inspectors. The sets'
// colours are written into the document, so they are colour values, not the app's tokens, and look
// the same in every palette. Every hex value here is `#rrggbb` in lower case: the field lowers the
// value it is given, and the colours React Aria hands back, once each, where they come in.
import { Icon } from "@laminapdf/icons/react";
import { type CSSProperties, type ReactNode, useContext, useId, useState } from "react";
import {
  Button,
  ColorSwatch,
  ColorSwatchPicker,
  ColorSwatchPickerItem,
  OverlayTriggerStateContext,
} from "react-aria-components";
import { Popover, PopoverTrigger } from "../overlays/popover.js";
import { CustomPicker, type CustomSwatch } from "./swatches.js";

/** One colour of a set: its name and its value as `#rrggbb` in lower case. */
export interface NamedColour {
  readonly name: string;
  readonly hex: string;
}

/** A named set of colours ("Standard"). */
export interface ColourSet {
  readonly name: string;
  readonly colours: readonly NamedColour[];
}

/** Props of `ColourSetsField`. */
export interface ColourSetsFieldProps {
  /** The field's visible label ("Colour"), which also names the button. */
  label: string;
  /** The sets, the default one first. */
  sets: readonly ColourSet[];
  /** The colour in use as `#rrggbb`, or `undefined` when none is known. */
  value: string | undefined;
  /** What the button says while no colour is known ("As in the file"). */
  unknownLabel: string;
  /** Called with `#rrggbb` in lower case when a colour is chosen from a set or the picker. */
  onChange: (hex: string) => void;
  /** "Pick a colour…": the button that shows the picker under the sets. */
  pickLabel: string;
  /** The picker's controls' names. */
  picker: Omit<CustomSwatch, "value" | "onChange">;
  /** Whether the field can't be used. */
  isDisabled?: boolean;
}

/** The field: the colour in use as a dot and its name (or its hex value), opening the sets. */
export function ColourSetsField(props: ColourSetsFieldProps): ReactNode {
  const labelId = useId();
  const valueId = useId();
  const value = props.value?.toLowerCase();
  const named = props.sets.flatMap((set) => set.colours).find((colour) => colour.hex === value);
  return (
    <div className="paper-colour-sets">
      <span className="paper-field-label" id={labelId}>
        {props.label}
      </span>
      <PopoverTrigger>
        <Button
          className="paper-input paper-select-button paper-colour-sets-button"
          aria-labelledby={`${labelId} ${valueId}`}
          isDisabled={props.isDisabled === true}
        >
          {/* `--swatch` is a custom property, which CSSProperties doesn't list. */}
          <span className="paper-colour-sets-dot" style={{ "--swatch": value ?? "transparent" } as CSSProperties} />
          <span id={valueId}>{named?.name ?? value?.toUpperCase() ?? props.unknownLabel}</span>
          <Icon name="chevron-down" size={16} />
        </Button>
        <Popover aria-label={props.label}>
          <SetsPanel {...props} value={value} />
        </Popover>
      </PopoverTrigger>
    </div>
  );
}

/** The popover's content: the sets as one grid of swatches, then Pick a colour… and its picker; `value` is lowered. */
function SetsPanel(props: ColourSetsFieldProps): ReactNode {
  const popover = useContext(OverlayTriggerStateContext);
  const [picking, setPicking] = useState(false);
  const choose = (hex: string) => {
    props.onChange(hex.toLowerCase());
    popover?.close();
  };
  return (
    <div className="paper-colour-sets-panel">
      <SetsGrid sets={props.sets} label={props.label} value={props.value} onChoose={choose} />
      <Button className="paper-colour-sets-pick" aria-expanded={picking} onPress={() => setPicking((on) => !on)}>
        <Icon name={picking ? "chevron-up" : "chevron-down"} size={16} />
        {props.pickLabel}
      </Button>
      {picking ? (
        // The picker passes a colour on once a drag ends or a value is typed; the popover stays
        // open, so the colour can be tried again.
        <CustomPicker
          custom={{ ...props.picker, value: props.value, onChange: (hex) => props.onChange(hex.toLowerCase()) }}
        />
      ) : null}
    </div>
  );
}

/** Transparent, written `#rgba`: no swatch is, so the grid shows none chosen. */
const NO_SWATCH = "#0000";

/**
 * Every set's swatches as one grid, a set to a row, so the arrow keys move through all of them
 * (up and down between sets) and Enter chooses. Each set's name is a caption over its row, drawn
 * on a layer of its own beside the grid: a list box holds only its options.
 */
function SetsGrid({
  sets,
  label,
  value,
  onChoose,
}: {
  sets: readonly ColourSet[];
  label: string;
  value: string | undefined;
  onChoose: (hex: string) => void;
}): ReactNode {
  const colours = sets.flatMap((set) => set.colours);
  const shown = colours.some((colour) => colour.hex === value);
  // A set to a row: the sets hold as many colours each, so the first's count is every row's.
  const columns = sets[0]?.colours.length ?? 0;
  return (
    <div className="paper-colour-sets-grid" style={{ "--set-columns": columns } as CSSProperties}>
      <div className="paper-colour-set-names">
        {sets.map((set) => (
          <span key={set.name} className="paper-colour-set-name">
            {set.name}
          </span>
        ))}
      </div>
      <ColorSwatchPicker
        className="paper-colour-set-swatches"
        aria-label={label}
        // A colour of no set shows none chosen.
        value={shown && value !== undefined ? value : NO_SWATCH}
        onChange={(colour) => onChoose(colour.toString("hex"))}
      >
        {colours.map((colour) => (
          <ColorSwatchPickerItem key={colour.hex} color={colour.hex} className="paper-colour-set-item">
            <ColorSwatch colorName={colour.name} className="paper-colour-set-swatch" />
          </ColorSwatchPickerItem>
        ))}
      </ColorSwatchPicker>
    </div>
  );
}
