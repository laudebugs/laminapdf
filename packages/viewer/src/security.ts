// The open document's protection, over a ViewerClient (Paper G06): how it is protected now, the
// permissions password that lifts its limits, and the names of the signatures a rewrite removes.
// They are functions rather than the client's methods, so an app that loads its protection dialogs
// later loads these with them. A password crosses to the worker with its call and is kept only
// there, while the document is open.

import type { ViewerCallOptions, ViewerClient } from "./client.js";
import type { DocumentSecurity, SignatureName } from "./protocol.js";

/** The open document's ID, as the worker names it (0 names none: the worker answers `disposed`). */
const opened = (client: ViewerClient) => client.document?.id ?? 0;

/**
 * How the open document is protected now: its file's encryption (never a key), what that forbids
 * whoever opened it, whether the file asks for a password, and a protect or a removal waiting for
 * the save.
 *
 * @since 0.9.0
 */
export function documentSecurity(client: ViewerClient, call?: ViewerCallOptions): Promise<DocumentSecurity> {
  return client.call("security", [opened(client)], call);
}

/**
 * Checks `password` as the open document's permissions (owner) password: once it matches, the
 * file's limits no longer apply to it and its protection may be removed or changed. Give what it
 * answers to the edit session (`viewer.edits.permit(security.forbidden)`). The page keeps nothing.
 *
 * @throws `wrong-password` when it isn't the permissions password (nothing changes);
 *   `not-encrypted` for a file that isn't encrypted.
 *
 * @since 0.9.0
 */
export function authenticateOwner(
  client: ViewerClient,
  password: string,
  call?: ViewerCallOptions,
): Promise<DocumentSecurity> {
  return client.call("authenticateOwner", [password, opened(client)], call);
}

/**
 * What the signatures in `fields` (field IDs, as a save plan names them) say of themselves: their
 * field's name, the signer's name and the day they were signed, unchecked. A notice names them
 * before a rewrite removes them.
 *
 * @since 0.9.0
 */
export function signatureNames(
  client: ViewerClient,
  fields: readonly string[],
  call?: ViewerCallOptions,
): Promise<SignatureName[]> {
  return client.call("signatureNames", [fields, opened(client)], call);
}
