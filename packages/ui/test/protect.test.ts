import { describe, expect, it } from "vitest";
import {
  choicesFrom,
  DEFAULT_CHOICES,
  inspectorFacts,
  limitsText,
  needsPermissionsPassword,
  type ProtectChoices,
  type ProtectionInfo,
  type ProtectionPermissions,
  protectOptions,
  protectProblems,
  signatureText,
  statusText,
  summaryFacts,
} from "../src/security/protect.ts";
import { type ProtectHost, type ProtectionNow, ProtectFlow } from "../src/security/protect-flow.ts";

/** The fixture passwords: the flow is given them and must keep neither. */
const OPEN = "open-pw";
const OWNER = "owner-pw";

const ALL: ProtectionPermissions = {
  print: true,
  printHighQuality: true,
  modify: true,
  copy: true,
  annotate: true,
  fillForms: true,
  accessibility: true,
  assemble: true,
};

function info(over: Partial<ProtectionInfo> = {}, permissions: Partial<ProtectionPermissions> = {}): ProtectionInfo {
  return {
    handler: "Standard",
    version: 5,
    revision: 6,
    keyBits: 256,
    stringCipher: "aes-256",
    streamCipher: "aes-256",
    encryptMetadata: true,
    permissions: { ...ALL, ...permissions },
    permissionBits: 0xfffffffc,
    openedWith: "user",
    ...over,
  };
}

const limits = (over: Partial<ProtectChoices> = {}): ProtectChoices => ({ ...DEFAULT_CHOICES, limit: true, ...over });

describe("the Protect dialog's checks", () => {
  it("asks for an open password, typed twice the same", () => {
    expect(protectProblems(DEFAULT_CHOICES, { open: "", again: "", permissions: "" })).toEqual({ open: "empty" });
    expect(protectProblems(DEFAULT_CHOICES, { open: OPEN, again: "open", permissions: "" })).toEqual({
      again: "mismatch",
    });
    expect(protectProblems(DEFAULT_CHOICES, { open: OPEN, again: OPEN, permissions: "" })).toEqual({});
  });

  it("asks for a permissions password with limits, different from the open one", () => {
    expect(protectProblems(limits(), { open: OPEN, again: OPEN, permissions: "" })).toEqual({ permissions: "empty" });
    expect(protectProblems(limits(), { open: OPEN, again: OPEN, permissions: OPEN })).toEqual({ permissions: "same" });
    expect(protectProblems(limits({ requireOpen: false }), { open: "", again: "", permissions: OWNER })).toEqual({});
  });

  it("refuses to protect with neither a password to open nor limits", () => {
    const none = { ...DEFAULT_CHOICES, requireOpen: false };
    expect(protectProblems(none, { open: "", again: "", permissions: "" })).toEqual({ nothing: true });
  });
});

describe("what a protect asks for (E11 plan §2.1)", () => {
  it("maps each control to its permission", () => {
    const options = protectOptions(
      limits({ printing: "lowResolution", copy: false, fillForms: true, comment: false, assemble: false }),
      { open: OPEN, again: OPEN, permissions: OWNER },
    );
    expect(options).toEqual({
      user: OPEN,
      owner: OWNER,
      permissions: { print: "lowResolution", copy: false, fillForms: true, comment: false, assemble: false },
      encryptMetadata: true,
    });
  });

  it("allows everything and leaves the permissions password to the save without limits", () => {
    const options = protectOptions(
      { ...DEFAULT_CHOICES, printing: "none", copy: false, encryptMetadata: false },
      { open: OPEN, again: OPEN, permissions: OWNER },
    );
    expect(options).toEqual({
      user: OPEN,
      owner: "",
      permissions: { print: "highResolution", copy: true, fillForms: true, comment: true, assemble: true },
      encryptMetadata: false,
    });
  });

  it("opens without a password when none is asked for", () => {
    const options = protectOptions(limits({ requireOpen: false }), { open: OPEN, again: OPEN, permissions: OWNER });
    expect([options.user, options.owner]).toEqual(["", OWNER]);
  });

  it("starts Change passwords or limits… with the file's limits", () => {
    const limited = info({ encryptMetadata: false }, { printHighQuality: false, copy: false, assemble: false });
    expect(choicesFrom(limited, true)).toEqual({
      requireOpen: true,
      limit: true,
      printing: "lowResolution",
      copy: false,
      fillForms: true,
      comment: true,
      assemble: false,
      encryptMetadata: false,
    });
    expect(choicesFrom(info(), false)).toMatchObject({ requireOpen: false, limit: false, printing: "highResolution" });
  });
});

describe("the protection's words", () => {
  it("says the limits in a line, and None without any", () => {
    expect(limitsText({ ...ALL, printHighQuality: false, copy: false, assemble: false })).toBe(
      "Printing low resolution only · no copying · no page changes",
    );
    expect(limitsText({ ...ALL, print: false, modify: false })).toBe("No printing · no changes to the content");
    expect(limitsText(ALL)).toBe("None");
  });

  it("names the cipher and which password opened the file in the status item", () => {
    expect(statusText(info(), true)).toBe("Protected · AES-256 · opened with the open password");
    expect(statusText(info({ openedWith: "owner" }), true)).toBe(
      "Protected · AES-256 · opened with the permissions password",
    );
    expect(statusText(info({ keyBits: 128, streamCipher: "rc4", stringCipher: "rc4" }), false)).toBe(
      "Protected · RC4 128-bit · opened without a password",
    );
  });

  it("summarises the protection as the remove dialog and the panel list it, with no key", () => {
    expect(summaryFacts(info(), true).map((f) => `${f.label}: ${f.value}`)).toEqual([
      "Encryption: AES-256 (standard security, revision 6)",
      "To open: Password required",
      "Limits: None",
      "Information: Title and author encrypted",
    ]);
    expect(
      inspectorFacts(info({ stringCipher: "aes-128", keyBits: 128, streamCipher: "aes-128" }), true),
    ).toContainEqual({ label: "Key length", value: "128 bits" });
  });

  it("needs the permissions password only when the open password restricts", () => {
    expect(needsPermissionsPassword(info())).toBe(false);
    expect(needsPermissionsPassword(info({}, { modify: false }))).toBe(true);
    expect(needsPermissionsPassword(info({ openedWith: "owner" }, { copy: false }))).toBe(false);
  });

  it("names a signature by its signer, field and day", () => {
    expect(signatureText({ kind: "approval", signer: "Amara Okafor", field: "Chair", date: "29 Oct 2026" })).toBe(
      "Amara Okafor (Chair), signed on 29 Oct 2026",
    );
    expect(signatureText({ kind: "approval", field: "Sig1" })).toBe("the signature in the Sig1 field");
  });
});

/** A host that records what it is given, and whose answers a test sets. */
class FakeHost implements ProtectHost {
  now: ProtectionNow = { info: undefined, needsPassword: false, pending: undefined };
  owner = OWNER;
  removeRefuses = false;
  readonly given: unknown[] = [];
  security = async () => this.now;
  signatures = async () => [];
  claimsPdfa = async () => false;
  protect = async (options: unknown) => {
    this.given.push(options);
    return true;
  };
  protectCopy = async () => true;
  authenticate = async (password: string) => {
    if (password !== this.owner) throw Object.assign(new Error("wrong-password"), { code: "wrong-password" });
    this.now = {
      ...this.now,
      info: this.now.info === undefined ? undefined : { ...this.now.info, openedWith: "owner" },
    };
  };
  remove = async () => {
    if (this.removeRefuses) throw Object.assign(new Error("no"), { code: "owner-password-required" });
  };
}

describe("the protect flow", () => {
  it("protects with what the fields hold and keeps no password in its state", async () => {
    const host = new FakeHost();
    const flow = new ProtectFlow(host);
    await flow.openProtect();
    flow.choose({ limit: true });
    const seen: string[] = [];
    flow.subscribe(() => seen.push(JSON.stringify(flow.getState())));
    expect(await flow.protect({ open: OPEN, again: OPEN, permissions: OWNER }, false)).toBe(true);
    expect(host.given).toEqual([expect.objectContaining({ user: OPEN, owner: OWNER })]);
    expect(flow.getState().dialog.phase).toBe("closed");
    for (const state of [...seen, JSON.stringify(flow.getState())]) expect(state).not.toMatch(/open-pw|owner-pw/);
  });

  it("does nothing while the fields have a problem", async () => {
    const host = new FakeHost();
    const flow = new ProtectFlow(host);
    await flow.openProtect();
    expect(await flow.protect({ open: OPEN, again: "", permissions: "" }, false)).toBe(false);
    expect(host.given).toEqual([]);
  });

  it("removes with no field for a file opened with the permissions password", async () => {
    const host = new FakeHost();
    host.now = { info: info({ openedWith: "owner" }), needsPassword: true, pending: undefined };
    const flow = new ProtectFlow(host);
    await flow.openRemove();
    expect(flow.getState().dialog).toMatchObject({ phase: "remove", field: false });
    expect(await flow.remove("")).toBe(true);
  });

  it("says a wrong permissions password doesn't match and removes nothing, then removes with the right one", async () => {
    const host = new FakeHost();
    host.now = { info: info({}, { modify: false }), needsPassword: true, pending: undefined };
    const flow = new ProtectFlow(host);
    await flow.openRemove();
    expect(await flow.remove("")).toBe(false);
    expect(flow.getState().dialog).toMatchObject({ wrong: "empty" });
    expect(await flow.remove(OPEN)).toBe(false);
    expect(flow.getState().dialog).toMatchObject({ phase: "remove", wrong: "wrong", field: true });
    expect(await flow.remove(OWNER)).toBe(true);
    expect(JSON.stringify(flow.getState())).not.toMatch(/open-pw|owner-pw/);
  });

  it("asks for the permissions password when the core refuses a removal the info allowed", async () => {
    const host = new FakeHost();
    host.now = { info: info(), needsPassword: true, pending: undefined };
    host.removeRefuses = true;
    const flow = new ProtectFlow(host);
    await flow.openRemove();
    expect(await flow.remove("")).toBe(false);
    expect(flow.getState().dialog).toMatchObject({ phase: "remove", field: true });
  });

  it("opens Protect from Change passwords or limits…, pre-filled, once the permissions password matched", async () => {
    const host = new FakeHost();
    host.now = { info: info({}, { modify: false, copy: false }), needsPassword: true, pending: undefined };
    const flow = new ProtectFlow(host);
    await flow.openRemove();
    expect(await flow.change(OWNER)).toBe(true);
    expect(flow.getState().dialog).toMatchObject({
      phase: "protect",
      change: true,
      choices: { limit: true, copy: false },
    });
  });

  it("opens the summary first when Protect is asked for on a file that needs the permissions password", async () => {
    const host = new FakeHost();
    host.now = { info: info({}, { modify: false }), needsPassword: true, pending: undefined };
    const flow = new ProtectFlow(host);
    await flow.openProtect();
    expect(flow.getState().dialog).toMatchObject({ phase: "remove", field: true });
  });
});
