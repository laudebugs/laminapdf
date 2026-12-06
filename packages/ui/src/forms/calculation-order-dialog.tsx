// Form design's Calculation order dialog (Paper P05): the form's calculated fields in the order
// they run (`/CO`), each with Move up and Move down. A total that reads another total must come
// after it. Each move is one edit the app makes; the list follows the order it is given.

import type { ReactNode } from "react";
import { Button, IconButton } from "../components/button.js";
import { laterMessage } from "../later-messages.js";
import { Dialog } from "../overlays/dialog.js";

/** A calculated field, as the dialog lists it. */
export interface CalculatedField {
  readonly id: string;
  readonly name: string;
}

/** Props of `CalculationOrderDialog`. */
export interface CalculationOrderDialogProps {
  /** The calculated fields in the order they run; the dialog is closed without them. */
  readonly fields: readonly CalculatedField[] | undefined;
  /** Sets the order: every calculated field's ID, in the new order. */
  readonly onOrder: (ids: readonly string[]) => void;
  /** Closes the dialog: Done, Escape or a click outside. */
  readonly onClose: () => void;
}

/** `ids` with the one at `at` swapped with its neighbour `by` places away. */
export function moved(ids: readonly string[], at: number, by: -1 | 1): string[] {
  const next = [...ids];
  const other = at + by;
  const a = next[at];
  const b = next[other];
  if (a === undefined || b === undefined) return next;
  next[at] = b;
  next[other] = a;
  return next;
}

/** The Calculation order dialog. */
export function CalculationOrderDialog({ fields, onOrder, onClose }: CalculationOrderDialogProps): ReactNode {
  const list = fields ?? [];
  const ids = list.map((f) => f.id);
  return (
    <Dialog
      isOpen={fields !== undefined}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={laterMessage("form.design.calculationOrder")}
      description={laterMessage(
        list.length === 0 ? "form.design.calculationOrderNone" : "form.design.calculationOrderHelp",
      )}
      closeLabel={laterMessage("form.design.calculationOrderDone")}
      size="form"
      actions={<Button onPress={onClose}>{laterMessage("form.design.calculationOrderDone")}</Button>}
    >
      <ol className="paper-design-calculations">
        {list.map((field, at) => (
          <li key={field.id} className="paper-design-calculation" data-field={field.id}>
            <span className="paper-design-calculation-name">{field.name}</span>
            <IconButton
              label={laterMessage("form.design.calculationUp", { name: field.name })}
              icon="chevron-up"
              size={28}
              isDisabled={at === 0}
              onPress={() => onOrder(moved(ids, at, -1))}
            />
            <IconButton
              label={laterMessage("form.design.calculationDown", { name: field.name })}
              icon="chevron-down"
              size={28}
              isDisabled={at === list.length - 1}
              onPress={() => onOrder(moved(ids, at, 1))}
            />
          </li>
        ))}
      </ol>
    </Dialog>
  );
}
