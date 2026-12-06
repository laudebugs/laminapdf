// The View settings popover's Page layout field (D9h): one page at a time, two pages side by side
// or one continuous column. The same names as the command palette's and the desktop's View menu.

import type { ReactNode } from "react";
import { Radio, RadioGroup } from "../components/choice.js";
import { message } from "../messages.js";

/** The page layouts, in the order the field and the menus list them. */
export const PAGE_LAYOUTS = ["single", "two-up", "continuous"] as const;
/** A page layout: `@laminapdf/viewer`'s `PageArrangement`, by name. */
export type PageLayoutName = (typeof PAGE_LAYOUTS)[number];

/** Props of `PageLayoutField`. */
export interface PageLayoutFieldProps {
  /** The layout the viewer shows. */
  readonly value: PageLayoutName;
  /** Called when the user chooses a layout. */
  readonly onChange: (layout: PageLayoutName) => void;
}

/** The three layouts as radios; a choice applies at once. */
export function PageLayoutField({ value, onChange }: PageLayoutFieldProps): ReactNode {
  return (
    <RadioGroup
      label={message("command.view.page-layout")}
      value={value}
      onChange={(next) => onChange(next as PageLayoutName)}
    >
      {PAGE_LAYOUTS.map((layout) => (
        <Radio key={layout} value={layout}>
          {message(`choice.${layout}`)}
        </Radio>
      ))}
    </RadioGroup>
  );
}
