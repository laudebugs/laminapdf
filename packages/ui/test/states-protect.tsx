// The Protect and Remove protection dialogs' states (Paper G06), the protection panel and the
// status bar's security item, and the permissions password a page copy asks for, for the axe and
// size tests and the gallery: an unprotected file, limits, a signed file, a PDF/A file, a failed
// try; the remove dialog with its field, a wrong password and none needed.

import type { ReactElement } from "react";
import {
  CopyOutDialog,
  DEFAULT_PROTECT_CHOICES,
  PasswordField,
  ProtectDialog,
  type ProtectionInfo,
  ProtectionPanel,
  ProtectionStatus,
  type ProtectPhase,
  type RemovePhase,
  RemoveProtectionDialog,
} from "../src/editing.ts";

/** One state of a component (states.tsx's `Example`). */
interface ProtectExample {
  component: string;
  state: string;
  element: () => ReactElement;
}

const noop = () => {};

const INFO: ProtectionInfo = {
  handler: "Standard",
  version: 5,
  revision: 6,
  keyBits: 256,
  stringCipher: "aes-256",
  streamCipher: "aes-256",
  encryptMetadata: true,
  permissions: {
    print: true,
    printHighQuality: false,
    modify: false,
    copy: false,
    annotate: true,
    fillForms: true,
    accessibility: true,
    assemble: false,
  },
  permissionBits: 0xfffff0c4,
  openedWith: "user",
};

const PROTECT: ProtectPhase = {
  phase: "protect",
  choices: DEFAULT_PROTECT_CHOICES,
  change: false,
  signatures: [],
  pdfa: false,
  busy: undefined,
  error: undefined,
};

const REMOVE: RemovePhase = {
  phase: "remove",
  purpose: "remove",
  given: false,
  info: INFO,
  needsPassword: true,
  field: true,
  wrong: undefined,
  busy: false,
  error: undefined,
};

const protect = (state: Partial<ProtectPhase>) => (
  <ProtectDialog state={{ ...PROTECT, ...state }} onChoose={noop} onProtect={noop} onClose={noop} />
);

const remove = (state: Partial<RemovePhase>) => (
  <RemoveProtectionDialog
    state={{ ...REMOVE, ...state }}
    onRemove={noop}
    onChange={noop}
    onPermit={noop}
    onClose={noop}
  />
);

const SIGNED = [{ kind: "approval", signer: "Amara Okafor", field: "Chair", date: "29 Oct 2026" }];

const NOW = { info: INFO, needsPassword: true, pending: undefined };

const LIMITED = { ...DEFAULT_PROTECT_CHOICES, limit: true, printing: "lowResolution" as const, copy: false };

/** The protection dialogs, panel and item, in each state. */
export const protectExamples: ProtectExample[] = [
  { component: "ProtectDialog", state: "an unprotected file", element: () => protect({}) },
  {
    component: "ProtectDialog",
    state: "with limits",
    element: () =>
      protect({ choices: { ...DEFAULT_PROTECT_CHOICES, limit: true, printing: "lowResolution", copy: false } }),
  },
  { component: "ProtectDialog", state: "a signed file", element: () => protect({ signatures: SIGNED }) },
  { component: "ProtectDialog", state: "a PDF/A file", element: () => protect({ pdfa: true }) },
  {
    component: "ProtectDialog",
    state: "a try that failed",
    element: () => protect({ error: "this device gave no random numbers to encrypt with." }),
  },
  { component: "RemoveProtectionDialog", state: "the permissions password needed", element: () => remove({}) },
  { component: "RemoveProtectionDialog", state: "a wrong password", element: () => remove({ wrong: "wrong" }) },
  {
    component: "RemoveProtectionDialog",
    state: "opened with the permissions password",
    element: () => remove({ field: false, info: { ...INFO, openedWith: "owner" } }),
  },
  {
    component: "RemoveProtectionDialog",
    state: "changing a limited file's protection",
    element: () => remove({ purpose: "change" }),
  },
  {
    component: "RemoveProtectionDialog",
    state: "entering the permissions password",
    element: () => remove({ purpose: "permit" }),
  },
  {
    component: "ProtectionPanel",
    state: "a protected file",
    element: () => (
      <ProtectionPanel
        now={NOW}
        isOpen
        fileName="Q3-board-report-protected.pdf"
        onChange={noop}
        onRemove={noop}
        onPermit={noop}
        onClose={noop}
      />
    ),
  },
  {
    component: "ProtectionPanel",
    state: "a protect waiting for the save",
    element: () => (
      <ProtectionPanel
        now={{ info: undefined, needsPassword: false, pending: "set", pendingChoices: LIMITED }}
        isOpen
        fileName="Q3-board-report.pdf"
        onChange={noop}
        onRemove={noop}
        onClose={noop}
      />
    ),
  },
  {
    component: "ProtectionStatus",
    state: "protected when saved",
    element: () => (
      <ProtectionStatus
        now={{ info: undefined, needsPassword: false, pending: "set" }}
        expanded={false}
        onPress={noop}
      />
    ),
  },
  {
    component: "ProtectionStatus",
    state: "opened with the open password",
    element: () => <ProtectionStatus now={NOW} expanded={false} onPress={noop} />,
  },
  {
    component: "CopyOutDialog",
    state: "a file whose limits forbid copying",
    element: () => <CopyOutDialog ask={{ name: "Q3-board-report-protected.pdf", wrong: false }} onAnswer={noop} />,
  },
  {
    component: "CopyOutDialog",
    state: "a wrong password",
    element: () => <CopyOutDialog ask={{ name: "Q3-board-report-protected.pdf", wrong: true }} onAnswer={noop} />,
  },
  {
    component: "PasswordField",
    state: "with its help",
    element: () => (
      <PasswordField
        label="Open password"
        showLabel="Show the open password"
        inputRef={{ current: null }}
        help="Lamina PDF can’t recover it: store it somewhere safe."
      />
    ),
  },
];
