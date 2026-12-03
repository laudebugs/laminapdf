// The open document's protection as the Protect dialog, the Remove protection dialog and the
// status bar read it (Paper G06): the base file's encryption, what it forbids whoever opened it,
// and a change waiting for the save; the permissions password a person gives to lift the limits;
// and the names a signed-file notice gives the signatures a rewrite removes. The password stays
// in this worker: it is checked by the model, made again in a text-capable copy (`followEdit`)
// and never answered back to the page.

import type { RenderSource } from "@laminapdf/render";
import { type CosValue, Document, isLaminaPdfError } from "@laminapdf/sdk";
import type { DocumentSecurity, PendingProtection, SignatureName } from "../protocol.js";
import { current, followEdit, forbiddenBy, keepKey, type Open, textModel } from "./document.js";
import { isSavedSource, serial } from "./edit.js";

/** Whether each saved file asks for a password to open, by its bytes, once read. */
const asks = new WeakMap<RenderSource, boolean>();

/**
 * Whether document `opened`'s file as opened or last saved asks for a password. The file opened
 * answers as its open did; one a save wrote (in memory, so reading it copies nothing) is tried
 * without a password, once.
 */
function needsPassword(opened: Open): boolean {
  const { source } = opened.edit;
  const fallback = opened.answer?.document.needsPassword ?? false;
  if (!isSavedSource(source)) return fallback;
  const known = asks.get(source);
  if (known !== undefined) return known;
  const bytes = source.readSync(0, source.size);
  if (bytes === undefined) return fallback;
  let answer = fallback;
  try {
    Document.open(bytes).free();
    answer = false;
  } catch (e) {
    if (isLaminaPdfError(e, "password-required")) answer = true;
  }
  asks.set(source, answer);
  return answer;
}

/** The `setEncryption` args `args` without their passwords: whether each was given. */
function pendingOf(args: Record<string, unknown>): PendingProtection {
  const given = (password: unknown) => typeof password === "string" && password !== "";
  const permissions = (args.permissions ?? {}) as Partial<PendingProtection["permissions"]>;
  return {
    requireOpen: given(args.user),
    limit: given(args.owner),
    permissions: {
      print: permissions.print ?? "highResolution",
      copy: permissions.copy ?? true,
      fillForms: permissions.fillForms ?? true,
      comment: permissions.comment ?? true,
      assemble: permissions.assemble ?? true,
    },
    encryptMetadata: args.encryptMetadata !== false,
  };
}

/**
 * The protect the next save writes, without its passwords: the newest protection step done, else
 * the newest the depth limit dropped.
 */
function pendingProtection(opened: Open): PendingProtection | undefined {
  const { edit } = opened;
  const { steps, position } = edit.session;
  const step = steps
    .slice(0, position)
    .filter((s) => edit.security.has(s.id))
    .at(-1);
  const ops = step === undefined ? edit.security.floor() : edit.security.made(step.id);
  const protect = ops?.find((op) => op.op === "setEncryption");
  return protect === undefined ? undefined : pendingOf(protect.args as Record<string, unknown>);
}

/** How document `opened` is protected now. */
function securityOf(opened: Open): DocumentSecurity {
  const { model } = opened;
  const pending = model.hasPendingEncryption() ? "set" : model.removesEncryption() ? "remove" : undefined;
  const info = model.encryptionInfo();
  const protect = pending === "set" ? pendingProtection(opened) : undefined;
  return {
    info,
    forbidden: forbiddenBy(model),
    pending,
    needsPassword: info === undefined ? false : needsPassword(opened),
    ...(protect === undefined ? {} : { pendingProtection: protect }),
  };
}

/** How document `id` is protected now. */
export function security(id: number, signal: AbortSignal): Promise<DocumentSecurity> {
  const opened = current(id);
  return serial(opened, () => opened.model.ensure(() => securityOf(opened), { signal }));
}

/**
 * Checks `password` as document `id`'s permissions password. On success the model and any
 * text-capable copy count as opened with it, which lifts the limits and lets the protection
 * change; a wrong one throws `wrong-password` and changes nothing. The worker keeps it with the
 * document's other passwords and in the log a copy opened later makes again; both go with the
 * document.
 */
export function authenticateOwner(password: string, id: number, signal: AbortSignal): Promise<DocumentSecurity> {
  const opened = current(id);
  return serial(opened, async () => {
    const { model } = opened;
    await model.ensure(() => model.authenticateOwner(password), { signal });
    keepKey(opened, password);
    followEdit(opened, { owner: password });
    return securityOf(opened);
  });
}

/** The entry `key` of dictionary `value`, else undefined. */
function entry(value: CosValue | undefined, key: string): CosValue | undefined {
  if (value?.type !== "dictionary") return undefined;
  return value.entries.find(([name]) => name === key)?.[1];
}

/** `value`'s text when it is a string, else undefined. */
function text(value: CosValue | undefined): string | undefined {
  return value?.type === "string" && value.text.trim() !== "" ? value.text.trim() : undefined;
}

/** `value` itself, or the object it refers to. */
function resolved(model: Document, value: CosValue | undefined): CosValue | undefined {
  return value?.type === "reference" ? model.object(value.num)?.value : value;
}

/** A PDF date's day as ISO 8601 (`D:20261029…` → `2026-10-29`), else undefined. */
function pdfDay(date: string | undefined): string | undefined {
  const match = date === undefined ? null : /^(?:D:)?(\d{4})(\d{2})?(\d{2})?/.exec(date);
  if (match === null) return undefined;
  return `${match[1]}-${match[2] ?? "01"}-${match[3] ?? "01"}`;
}

/** The object number a field ID (`f12.0`) names, else undefined. */
function fieldObject(field: string): number | undefined {
  const match = /^f(\d+)\.\d+$/.exec(field);
  return match === null ? undefined : Number(match[1]);
}

/** What field `field`'s signature says of itself. */
function nameOf(model: Document, field: string): SignatureName {
  const num = fieldObject(field);
  const dict = num === undefined ? undefined : model.object(num)?.value;
  const signature = resolved(model, entry(dict, "V"));
  const fieldName = text(entry(dict, "TU")) ?? text(entry(dict, "T"));
  const signer = text(entry(signature, "Name"));
  const date = pdfDay(text(entry(signature, "M")));
  return {
    field,
    ...(fieldName === undefined ? {} : { fieldName }),
    ...(signer === undefined ? {} : { signer }),
    ...(date === undefined ? {} : { date }),
  };
}

/**
 * What the signatures in `fields` say of themselves (their field's name, the signer's name, the
 * day), read from document `id`'s text-capable copy as the object inspector reads. A field that
 * can't be read is named by its ID alone.
 */
export function signatureNames(fields: readonly string[], id: number, signal: AbortSignal): Promise<SignatureName[]> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(
      () =>
        fields.map((field) => {
          try {
            return nameOf(model, field);
          } catch {
            return { field };
          }
        }),
      { signal },
    );
  });
}
