// What a protected file's permission bits forbid whoever opened it, as the editors gate it (ISO
// 32000-2 Table 22): Comment mode's tools without the annotate bit (6), Edit mode's, the page
// marks and Form design without the modify bit (4), Organise's page changes without the assemble
// bit (11), and Fill & Sign without the fill-in bit (9). The owner (permissions) password lifts
// them all. The desktop engine's `forbidden_of` does the same; fixtures/security/forbidden.json
// pins both.

import type { Forbidden } from "../protocol.js";

/** The permission bits the editors gate on, as the SDK's `EncryptionInfo.permissions` names them. */
export interface GatedPermissions {
  readonly annotate: boolean;
  readonly modify: boolean;
  readonly assemble: boolean;
  readonly fillForms: boolean;
}

/** The tools `permissions` forbid a file opened with its `openedWith` password. */
export function forbiddenOf(permissions: GatedPermissions, openedWith: "user" | "owner"): Forbidden[] {
  if (openedWith === "owner") return [];
  const { annotate, modify, assemble, fillForms } = permissions;
  return [
    ...(annotate ? [] : (["comment"] as const)),
    ...(modify ? [] : (["edit"] as const)),
    ...(assemble ? [] : (["organise"] as const)),
    ...(fillForms ? [] : (["fill"] as const)),
  ];
}

/** The ops each tool's bit allows; every op not listed needs `edit` (bit 4, modify). */
const NEEDS: Readonly<Record<string, readonly Forbidden[]>> = {
  // Changing the protection: the core authorises it itself (the permissions password).
  setEncryption: [],
  removeEncryption: [],
  updateSaveMetadata: [],
  // Annotations, links among them (bit 6).
  addAnnot: ["comment"],
  updateAnnot: ["comment"],
  deleteAnnot: ["comment"],
  addReply: ["comment"],
  setReviewState: ["comment"],
  // A redaction mark is an annotation; applying it is an edit.
  markRedaction: ["comment"],
  addLink: ["comment"],
  updateLink: ["comment"],
  deleteLink: ["comment"],
  // Filling in the fields the form has (bit 9).
  setFieldValue: ["fill"],
  // Assembling: pages, and the outline's items (bit 11).
  rotatePage: ["organise"],
  rotatePages: ["organise"],
  insertBlankPages: ["organise"],
  deletePages: ["organise"],
  movePages: ["organise"],
  reversePages: ["organise"],
  duplicatePages: ["organise"],
  insertPagesFrom: ["organise"],
  replacePages: ["organise"],
  mergeDocuments: ["organise"],
  addOutlineItem: ["organise"],
  updateOutlineItem: ["organise"],
  moveOutlineItem: ["organise"],
  deleteOutlineItem: ["organise"],
};

/** Changing the content (bit 4): every op the table doesn't list. */
const EDIT: readonly Forbidden[] = ["edit"];

/**
 * The tools `op` needs the file to allow (ISO 32000-2 Table 22); none for a change of protection.
 * A sign into a field the form has needs `fill` (bit 9); one that makes a new signature field
 * needs `edit` and `comment` (bits 4 and 6), as creating any field does. `removeXfa` changes the
 * form's structure, so it needs `edit`. `fixtures/security/op-permissions.json` pins this and the
 * desktop engine's `needs_for`.
 *
 * @since 0.9.0
 */
export function needsFor(op: { readonly op: string; readonly args?: unknown }): readonly Forbidden[] {
  if (op.op === "sign") {
    const target = (op.args as { target?: { kind?: unknown } } | undefined)?.target;
    return target?.kind === "field" ? ["fill"] : ["edit", "comment"];
  }
  return Object.hasOwn(NEEDS, op.op) ? (NEEDS[op.op] ?? EDIT) : EDIT;
}

/** The first tool among `needs` that `forbidden` forbids, else undefined. */
export function refusedTool(needs: readonly Forbidden[], forbidden: readonly Forbidden[]): Forbidden | undefined {
  return needs.find((tool) => forbidden.includes(tool));
}
