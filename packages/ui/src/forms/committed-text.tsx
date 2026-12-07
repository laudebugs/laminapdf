// A text input that commits on Enter or blur, once: form design's inspector edits a field's name,
// label, options and limits with it, and each commit is one edit the app makes.

import { type ReactNode, useState } from "react";
import { TextArea, TextInput } from "../components/field.js";

/** A text committed when the field loses focus or Enter is pressed; it follows the value it is given. */
export function CommittedText({
  label,
  value,
  description,
  errorMessage,
  area,
  onCommit,
}: {
  label: string;
  value: string;
  description?: string;
  errorMessage?: string | undefined;
  area?: boolean;
  onCommit: (text: string) => void;
}): ReactNode {
  const [field, setField] = useState({ shown: value, text: value, handed: undefined as string | undefined });
  const current = field.shown === value ? field : { shown: value, text: value, handed: undefined };
  if (current !== field) setField(current);
  // Enter commits, and the blur that follows must not commit the same text again: one edit, one step.
  const commit = (again = false) => {
    if (current.text === value || (!again && current.text === current.handed)) return;
    setField({ ...current, handed: current.text });
    onCommit(current.text);
  };
  const Field = area === true ? TextArea : TextInput;
  return (
    <Field
      label={label}
      value={current.text}
      onChange={(text) => setField({ ...current, text })}
      onBlur={() => commit()}
      onKeyDown={(event) => {
        if (event.key === "Enter" && area !== true) commit(true);
      }}
      {...(description === undefined ? {} : { description })}
      {...(errorMessage === undefined ? {} : { errorMessage })}
    />
  );
}
