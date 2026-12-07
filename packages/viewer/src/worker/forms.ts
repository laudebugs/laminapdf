// The open document's form, read by Lamina PDF in the worker (the extract module, as the
// annotations are), for Fill & Sign's form layer: its fields with their widgets and values, and
// the order Tab visits each page's widgets in, and whether it has an XFA part. All are kept until an edit, since a value set on
// one field can change any page's widgets (`forgetForm`).

import type {
  FieldAction,
  FieldBehaviour,
  FieldCheck,
  FieldSuggestion,
  FormFields,
  FormScript,
  SubmitRequest,
  TabOrder,
  XfaFacts,
} from "@laminapdf/sdk";
import type { ShownText } from "../layers/form-rules.js";
import { textModel } from "./document.js";

/** The form as last read, until an edit. */
let fields: FormFields | undefined;
/** The form's XFA part as last read, without its packets, until an edit. */
let xfaFacts: { read: XfaFacts | undefined } | undefined;
/** Each page's tab order as last read, until an edit. */
const orders = new Map<number, TabOrder>();

/** The document's form fields, in the order the form lists them (cached). */
export async function formFields(signal: AbortSignal): Promise<FormFields> {
  if (fields !== undefined) return fields;
  const model = await textModel(signal);
  const read = await model.ensure(() => model.formFields(), { signal });
  fields = read;
  return read;
}

/** The form's XFA kind, or undefined when it has no XFA part (cached; the packets stay behind). */
export async function xfa(signal: AbortSignal): Promise<XfaFacts | undefined> {
  if (xfaFacts !== undefined) return xfaFacts.read;
  const model = await textModel(signal);
  const read = await model.ensure(() => model.xfaFacts(), { signal });
  xfaFacts = { read };
  return read;
}

/** What field `id` does when pressed (read when asked: a press is rare, and nothing runs). */
export async function formActions(id: string, signal: AbortSignal): Promise<readonly FieldAction[]> {
  const model = await textModel(signal);
  return model.ensure(() => model.formActions(id), { signal });
}

/** The request submit action `index` of field `id` would make on the form as it is now. */
export async function submitRequest(id: string, index: number, signal: AbortSignal): Promise<SubmitRequest> {
  const model = await textModel(signal);
  return model.ensure(() => model.submitRequest(id, index), { signal });
}

/** What each field's helper calls do, by field ID: only the fields that have any (cached). */
let behaviours: Record<string, FieldBehaviour> | undefined;
/** What each formatted field shows, as last read (cached). */
let shown: Record<string, ShownText> | undefined;
/** The form's scripts as last read (cached). */
let scripts: FormScript[] | undefined;

/** The form's calculation order as last read (cached). */
let calculations: string[] | undefined;

/**
 * What the text and combo fields' keystroke, format, validate and calculate scripts do, as far as
 * they are helper calls, and which triggers aren't (cached; a field without any isn't listed).
 */
export async function formBehaviours(signal: AbortSignal): Promise<Record<string, FieldBehaviour>> {
  if (behaviours !== undefined) return behaviours;
  const form = await formFields(signal);
  const model = await textModel(signal);
  const read = await model.ensure(
    () => {
      const found: Record<string, FieldBehaviour> = {};
      for (const field of form.fields) {
        if (field.kind !== "text" && field.kind !== "comboBox") continue;
        const b = model.fieldBehaviour(field.id);
        if (b.keystroke || b.format || b.validate || b.calculate || b.notHandled.length > 0) found[field.id] = b;
      }
      return found;
    },
    { signal },
  );
  behaviours = read;
  return read;
}

/**
 * What each text field with a format shows for its value, by field ID: its text as the format
 * writes it, and whether a negative number's style draws it red (cached).
 */
export async function formShown(signal: AbortSignal): Promise<Record<string, ShownText>> {
  if (shown !== undefined) return shown;
  const form = await formFields(signal);
  const found = await formBehaviours(signal);
  const model = await textModel(signal);
  const read = await model.ensure(
    () => {
      const out: Record<string, ShownText> = {};
      for (const field of form.fields) {
        const text = field.value?.type === "text" ? field.value.value : "";
        if (!found[field.id]?.format || text === "") continue;
        const check = model.validateField(field.id, text);
        if (!check.refused) out[field.id] = { shown: check.shown, red: check.red };
      }
      return out;
    },
    { signal },
  );
  shown = read;
  return read;
}

/** `text` checked as field `id` would commit it, and what it would show; nothing changes. */
export async function validateField(id: string, text: string, signal: AbortSignal): Promise<FieldCheck> {
  const model = await textModel(signal);
  return model.ensure(() => model.validateField(id, text), { signal });
}

/** Every script of the form, with where it is and whether it is handled; never its text (cached). */
export async function formScripts(signal: AbortSignal): Promise<FormScript[]> {
  if (scripts !== undefined) return scripts;
  const model = await textModel(signal);
  const read = await model.ensure(() => model.formScripts(), { signal });
  scripts = read;
  return read;
}

/** The IDs of the form's calculated fields in the order their calculations run (cached). */
export async function calculationOrder(signal: AbortSignal): Promise<string[]> {
  if (calculations !== undefined) return calculations;
  const model = await textModel(signal);
  const read = await model.ensure(() => model.calculationOrder(), { signal });
  calculations = read;
  return read;
}

/** The order Tab visits page `index`'s widgets in (cached). */
export async function tabOrder(index: number, signal: AbortSignal): Promise<TabOrder> {
  const cached = orders.get(index);
  if (cached !== undefined) return cached;
  const model = await textModel(signal);
  const read = await model.ensure(() => model.tabOrder(index), { signal });
  orders.set(index, read);
  return read;
}

/**
 * The fields flat page `index` seems to ask for, from its lines, boxes and labels. Not kept: a
 * person asks for them once, and an accepted field changes what the next run skips.
 */
export async function suggestFields(index: number, signal: AbortSignal): Promise<FieldSuggestion[]> {
  const model = await textModel(signal);
  return model.ensure(() => model.suggestFields(index), { signal });
}

/** Forgets the form as read: an edit changed it, or the document closed. */
export function forgetForm(): void {
  fields = undefined;
  behaviours = undefined;
  shown = undefined;
  scripts = undefined;
  calculations = undefined;
  xfaFacts = undefined;
  orders.clear();
}
