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
