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
const NEEDS: Readonly<Record<string, Forbidden | null>> = {
  // Changing the protection: the core authorises it itself (the permissions password).
  setEncryption: null,
  removeEncryption: null,
  updateSaveMetadata: null,
  // Annotations, links among them (bit 6).
  addAnnot: "comment",
  updateAnnot: "comment",
  deleteAnnot: "comment",
  addReply: "comment",
  setReviewState: "comment",
  addLink: "comment",
  updateLink: "comment",
  deleteLink: "comment",
  // Filling in the form and signing it (bit 9).
  setFieldValue: "fill",
  sign: "fill",
  removeXfa: "fill",
  // Assembling: pages, and the outline's items (bit 11).
  rotatePage: "organise",
  rotatePages: "organise",
  insertBlankPages: "organise",
  deletePages: "organise",
  movePages: "organise",
  reversePages: "organise",
  duplicatePages: "organise",
  insertPagesFrom: "organise",
  replacePages: "organise",
  mergeDocuments: "organise",
  addOutlineItem: "organise",
  updateOutlineItem: "organise",
  moveOutlineItem: "organise",
  deleteOutlineItem: "organise",
};

/** The tool op `op` needs the file to allow, or null for one its permissions don't limit. */
export function needsFor(op: string): Forbidden | null {
  return Object.hasOwn(NEEDS, op) ? (NEEDS[op] ?? null) : "edit";
}

/** The first tool among `needs` that `forbidden` forbids, else undefined. */
export function refusedTool(
  needs: readonly (Forbidden | null)[],
  forbidden: readonly Forbidden[],
): Forbidden | undefined {
  return needs.find((tool): tool is Forbidden => tool !== null && forbidden.includes(tool));
}
