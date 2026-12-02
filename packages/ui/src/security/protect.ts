// What the Protect dialog, the Remove protection dialog and the protection summary decide, apart
// from how they look (Paper G06): the dialog's choices and what is wrong with its fields, the
// passwords and limits a protect asks for (E11 plan §2.1's table), the choices a protected file
// starts the dialog with, and the words for how a file is protected. The passwords never enter a
// state here: the dialog reads them from its own fields when it checks or protects, and the
// functions that take them keep nothing.

import { laterList, laterMessage } from "../later-messages.js";

/** How the file may be printed by a person without the permissions password. */
export type PrintingChoice = "highResolution" | "lowResolution" | "none";

/** The Printing select's options, in the order it lists them. */
export const PRINTING_CHOICES: readonly PrintingChoice[] = ["highResolution", "lowResolution", "none"];

/** What a file's permission bits allow, as the SDK's `EncryptionPermissions` in `EncryptionInfo`. */
export interface ProtectionPermissions {
  readonly print: boolean;
  readonly printHighQuality: boolean;
  readonly modify: boolean;
  readonly copy: boolean;
  readonly annotate: boolean;
  readonly fillForms: boolean;
  readonly accessibility: boolean;
  readonly assemble: boolean;
}

/** How a file is protected, as the SDK's `EncryptionInfo`: never a key. */
export interface ProtectionInfo {
  readonly handler: string;
  readonly version: number;
  readonly revision: number;
  readonly keyBits: number;
  readonly stringCipher: string;
  readonly streamCipher: string;
  readonly encryptMetadata: boolean;
  readonly permissions: ProtectionPermissions;
  readonly permissionBits: number;
  readonly openedWith: "user" | "owner";
}

/** The Protect dialog's choices besides the passwords, which never enter this state. */
export interface ProtectChoices {
  /** Require a password to open. */
  readonly requireOpen: boolean;
  /** Limit printing, copying and editing. */
  readonly limit: boolean;
  readonly printing: PrintingChoice;
  /** Copy text and images (bit 5). */
  readonly copy: boolean;
  /** Fill in forms and sign (bit 9). */
  readonly fillForms: boolean;
  /** Add comments (bit 6). */
  readonly comment: boolean;
  /** Insert, rotate or delete pages (bit 11). */
  readonly assemble: boolean;
  /** Also encrypt the title, author and other document information. */
  readonly encryptMetadata: boolean;
}

/** The choices the dialog opens with on a file that isn't protected: an open password, no limits. */
export const DEFAULT_CHOICES: ProtectChoices = {
  requireOpen: true,
  limit: false,
  printing: "highResolution",
  copy: true,
  fillForms: true,
  comment: true,
  assemble: true,
  encryptMetadata: true,
};

/** What the dialog's three password fields hold when it checks them. */
export interface ProtectPasswords {
  readonly open: string;
  readonly again: string;
  readonly permissions: string;
}

/** What is wrong with the dialog's fields, field by field; empty when it can protect. */
export interface ProtectProblems {
  /** The open password is empty. */
  readonly open?: "empty";
  /** Type it again doesn't match. */
  readonly again?: "mismatch";
  /** The permissions password is empty, or the same as the open password (which would lift the limits). */
  readonly permissions?: "empty" | "same";
  /** Neither a password to open nor limits is asked for: there is nothing to protect with. */
  readonly nothing?: true;
}

/** What is wrong with `choices` and `passwords`. */
export function protectProblems(choices: ProtectChoices, passwords: ProtectPasswords): ProtectProblems {
  const problems: { -readonly [K in keyof ProtectProblems]: ProtectProblems[K] } = {};
  if (!choices.requireOpen && !choices.limit) problems.nothing = true;
  if (choices.requireOpen) {
    if (passwords.open === "") problems.open = "empty";
    else if (passwords.again !== passwords.open) problems.again = "mismatch";
  }
  if (choices.limit) {
    if (passwords.permissions === "") problems.permissions = "empty";
    // At revision 6 a password that is both opens as the owner's, so the limits would bind no one.
    else if (choices.requireOpen && passwords.permissions === passwords.open) problems.permissions = "same";
  }
  return problems;
}

/** Whether `problems` lets the dialog protect. */
export function canProtect(problems: ProtectProblems): boolean {
  return Object.keys(problems).length === 0;
}

/** The SDK's `EncryptionOptions`, as a protect gives it. */
export interface ProtectOptions {
  readonly user: string;
  readonly owner: string;
  readonly permissions: {
    readonly print: PrintingChoice;
    readonly copy: boolean;
    readonly fillForms: boolean;
    readonly comment: boolean;
    readonly assemble: boolean;
  };
  readonly encryptMetadata: boolean;
}

/**
 * The passwords and limits a protect with `choices` and `passwords` asks for. Without limits the
 * permissions password is left empty: the save makes one, and the open password then allows
 * everything (E11 plan §2.1), so it is enough to remove the protection later.
 */
export function protectOptions(choices: ProtectChoices, passwords: ProtectPasswords): ProtectOptions {
  const { limit } = choices;
  return {
    user: choices.requireOpen ? passwords.open : "",
    owner: limit ? passwords.permissions : "",
    permissions: {
      print: limit ? choices.printing : "highResolution",
      copy: !limit || choices.copy,
      fillForms: !limit || choices.fillForms,
      comment: !limit || choices.comment,
      assemble: !limit || choices.assemble,
    },
    encryptMetadata: choices.encryptMetadata,
  };
}

/** The `setEncryption` op of `options`, as the SDK's `Op`. */
export function setEncryptionOp(options: ProtectOptions): {
  readonly op: "setEncryption";
  readonly args: ProtectOptions;
} {
  return { op: "setEncryption", args: options };
}

/** Whether `permissions` allow everything a protect can limit. */
function allowsEverything(permissions: ProtectionPermissions): boolean {
  const { print, printHighQuality, copy, annotate, fillForms, assemble } = permissions;
  return print && printHighQuality && copy && annotate && fillForms && assemble;
}

/** How `permissions` let the file be printed. */
function printingOf(permissions: ProtectionPermissions): PrintingChoice {
  if (!permissions.print) return "none";
  return permissions.printHighQuality ? "highResolution" : "lowResolution";
}

/**
 * The choices Change passwords or limits… opens the dialog with for a file protected as `info`
 * says; `needsPassword` says whether it asks for a password to open. The passwords start empty.
 */
export function choicesFrom(info: ProtectionInfo, needsPassword: boolean): ProtectChoices {
  const { permissions } = info;
  return {
    requireOpen: needsPassword,
    limit: !allowsEverything(permissions),
    printing: printingOf(permissions),
    copy: permissions.copy,
    fillForms: permissions.fillForms,
    comment: permissions.annotate,
    assemble: permissions.assemble,
    encryptMetadata: info.encryptMetadata,
  };
}

/** The cipher's name as people write it: "AES-256", "RC4 128-bit". */
export function cipherName(cipher: string, keyBits: number): string {
  if (cipher === "aes-256") return "AES-256";
  if (cipher === "aes-128") return "AES-128";
  if (cipher === "rc4") return `RC4 ${keyBits}-bit`;
  if (cipher === "identity") return laterMessage("protect.cipher.identity");
  return laterMessage("protect.cipher.other", { bits: keyBits });
}

/** The cipher the file's streams (its pages and images) are encrypted with. */
function fileCipher(info: ProtectionInfo): string {
  // Streams hold almost everything; a file whose streams use Identity still encrypts its strings.
  const cipher = info.streamCipher === "identity" ? info.stringCipher : info.streamCipher;
  return cipherName(cipher, info.keyBits);
}

/** "AES-256 (standard security, revision 6)". */
export function encryptionText(info: ProtectionInfo): string {
  return laterMessage("protect.summary.encryptionValue", { cipher: fileCipher(info), revision: info.revision });
}

/** What the limits are, in a line: "Printing low resolution only · no copying · no page changes", or "None". */
export function limitsText(permissions: ProtectionPermissions): string {
  const parts: string[] = [];
  if (!permissions.print) parts.push(laterMessage("protect.limit.noPrinting"));
  else if (!permissions.printHighQuality) parts.push(laterMessage("protect.limit.lowResolution"));
  if (!permissions.copy) parts.push(laterMessage("protect.limit.noCopying"));
  if (!permissions.modify) parts.push(laterMessage("protect.limit.noEditing"));
  if (!permissions.annotate) parts.push(laterMessage("protect.limit.noComments"));
  if (!permissions.fillForms) parts.push(laterMessage("protect.limit.noForms"));
  if (!permissions.assemble) parts.push(laterMessage("protect.limit.noPages"));
  if (parts.length === 0) return laterMessage("protect.limit.none");
  const [first = "", ...rest] = parts;
  return [first.charAt(0).toUpperCase() + first.slice(1), ...rest].join(" · ");
}

/** Which password opened the file, in words: "the open password", "the permissions password", "no password". */
export function openedWithText(info: ProtectionInfo, needsPassword: boolean): string {
  if (info.openedWith === "owner") return laterMessage("protect.opened.owner");
  return laterMessage(needsPassword ? "protect.opened.user" : "protect.opened.none");
}

/** The status bar's security item: "Protected · AES-256 · opened with the open password". */
export function statusText(info: ProtectionInfo, needsPassword: boolean): string {
  return laterMessage("protect.status", { cipher: fileCipher(info), opened: openedWithText(info, needsPassword) });
}

/** A row of the protection summary: a label over its value. */
export interface ProtectionFact {
  readonly label: string;
  readonly value: string;
}

/** The Remove protection dialog's summary: Encryption, To open, Limits, Information (G06-remove-security). */
export function summaryFacts(info: ProtectionInfo, needsPassword: boolean): ProtectionFact[] {
  return [
    { label: laterMessage("protect.summary.encryption"), value: encryptionText(info) },
    {
      label: laterMessage("protect.summary.open"),
      value: laterMessage(needsPassword ? "protect.summary.open.password" : "protect.summary.open.none"),
    },
    { label: laterMessage("protect.summary.limits"), value: limitsText(info.permissions) },
    {
      label: laterMessage("protect.summary.information"),
      value: laterMessage(info.encryptMetadata ? "protect.summary.information.yes" : "protect.summary.information.no"),
    },
  ];
}

/**
 * The protection panel's facts (the encryption inspector): the handler, its revision and
 * version, the ciphers, the key length, the permissions, the information and which password opened
 * the file. Never a key: the info holds none.
 */
export function inspectorFacts(info: ProtectionInfo, needsPassword: boolean): ProtectionFact[] {
  const strings = cipherName(info.stringCipher, info.keyBits);
  const streams = cipherName(info.streamCipher, info.keyBits);
  return [
    {
      label: laterMessage("protect.facts.handler"),
      value: info.handler === "Standard" ? laterMessage("protect.facts.standard") : info.handler,
    },
    {
      label: laterMessage("protect.facts.revision"),
      value: laterMessage("protect.facts.revisionValue", { revision: info.revision, version: info.version }),
    },
    {
      label: laterMessage("protect.facts.cipher"),
      value: strings === streams ? streams : laterMessage("protect.facts.ciphers", { streams, strings }),
    },
    {
      label: laterMessage("protect.facts.keyLength"),
      value: laterMessage("protect.facts.bits", { bits: info.keyBits }),
    },
    { label: laterMessage("protect.summary.limits"), value: limitsText(info.permissions) },
    {
      label: laterMessage("protect.summary.information"),
      value: laterMessage(info.encryptMetadata ? "protect.summary.information.yes" : "protect.summary.information.no"),
    },
    { label: laterMessage("protect.facts.opened"), value: openedWithText(info, needsPassword) },
  ];
}

/**
 * Whether removing or changing the protection needs the permissions password first: not for a
 * file opened with it, nor for one whose open password allows everything (E11 plan §2.2). The core
 * checks again, so a crafted file still asks once the removal is refused.
 */
export function needsPermissionsPassword(info: ProtectionInfo): boolean {
  if (info.openedWith === "owner") return false;
  return !(allowsEverything(info.permissions) && info.permissions.modify);
}

/** A signature a protect's rewrite removes, as the signed-file notice names it. */
export interface ProtectSignature {
  /** `approval`, `certification`, `docTimeStamp` or `usageRights`. */
  readonly kind: string;
  /** The name the signer gave (`/Name`): a claim, which the notice shows as given. */
  readonly signer?: string | undefined;
  /** The name of the field that holds it ("Chair"). */
  readonly field?: string | undefined;
  /** When it says it was signed, in words ("29 Oct 2026"). */
  readonly date?: string | undefined;
}

/** One signature in words: "Amara Okafor (Chair), signed with a certificate on 29 Oct 2026". */
export function signatureText(signature: ProtectSignature): string {
  const who =
    signature.signer === undefined
      ? signature.field === undefined
        ? laterMessage("protect.signed.unnamed")
        : laterMessage("protect.signed.field", { field: signature.field })
      : signature.field === undefined
        ? signature.signer
        : laterMessage("protect.signed.signerField", { signer: signature.signer, field: signature.field });
  return signature.date === undefined
    ? laterMessage("protect.signed.how", { who })
    : laterMessage("protect.signed.howWhen", { who, date: signature.date });
}

/** The signatures in a sentence list. */
export function signaturesText(signatures: readonly ProtectSignature[]): string {
  return laterList(signatures.map(signatureText));
}
