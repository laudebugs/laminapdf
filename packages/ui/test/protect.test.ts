import { describe, expect, it } from "vitest";
import written from "../../../fixtures/encrypted/written/expected.json" with { type: "json" };
import {
  choicesFrom,
  DEFAULT_CHOICES,
  inspectorFacts,
  limitsText,
  needsPermissionsPassword,
  type ProtectChoices,
  type ProtectionInfo,
  type ProtectionPermissions,
  pendingFacts,
  protectOptions,
  protectProblems,
  signatureText,
  statusLine,
  statusText,
  summaryFacts,
  tiedChoices,
} from "../src/security/protect.ts";
import { errorCode, ProtectFlow, type ProtectHost, type ProtectionNow } from "../src/security/protect-flow.ts";

/** The fixtures' passwords, read from their sidecars: no password is written in a test. */
const OPEN = written.files["r6-user.pdf"].password;
const OWNER = written.owner_password;

/** The fixture passwords: the flow is given them and must keep neither. */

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

  it("starts with limits for a file whose only limit is on changing its content", () => {
    expect(choicesFrom(info({}, { modify: false }), true)).toMatchObject({ limit: true });
  });

  it("keeps Fill in forms and sign ticked while Add comments is, as bit 6 grants filling", () => {
    expect(choicesFrom(info({}, { fillForms: false }), true)).toMatchObject({ comment: true, fillForms: true });
    const ticked = tiedChoices(limits({ comment: false, fillForms: false }), { comment: true });
    const unticked = tiedChoices(limits(), { fillForms: false });
    expect([ticked.fillForms, unticked.fillForms]).toEqual([true, true]);
    expect(tiedChoices(limits({ comment: false }), { fillForms: false }).fillForms).toBe(false);
  });
});

describe("what the next save writes", () => {
  const now = (over: Partial<ProtectionNow>): ProtectionNow => ({
    info: undefined,
    needsPassword: false,
    pending: undefined,
    ...over,
  });

  it("says a waiting protect or removal in the status item, before the file's protection", () => {
    expect([
      statusLine(now({ pending: "set" })),
      statusLine(now({ info: info(), pending: "set" })),
      statusLine(now({ info: info(), pending: "remove" })),
      statusLine(now({})),
    ]).toEqual(["Protected when saved", "Protection changes when saved", "Protection removed when saved", undefined]);
  });

  it("lists a waiting protect's limits, with changing the content always off", () => {
    const facts = pendingFacts(limits({ requireOpen: false, copy: false }));
    expect(facts.map((f) => f.value)).toEqual([
      "AES-256 (standard security, revision 6)",
      "No password",
      "No copying · no changes to the content",
      "Title and author encrypted",
    ]);
  });

  it("says the permissions password was given rather than opened with", () => {
    const given = info({ openedWith: "owner" });
    expect(statusText(given, true, true)).toBe("Protected · AES-256 · permissions password given");
    expect(inspectorFacts(given, true, true).at(-1)?.value).toBe("The open password, then the permissions password");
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

describe("when the flow reads the protection again", () => {
  /** A history of `ids`, `position` of them done. */
  const history = (ids: number[], position: number) => ({ steps: ids.map((id) => ({ id })), position });

  it("asks nothing for ordinary edits, undos and redos on a file that isn't protected", async () => {
    const host = new FakeHost();
    let asked = 0;
    host.security = async () => {
      asked += 1;
      return host.now;
    };
    const flow = new ProtectFlow(host);
    await flow.refresh();
    const opened = asked;
    for (const [ids, position] of [
      [[1], 1],
      [[1, 2], 2],
      [[1, 2], 1],
      [[1, 2], 2],
    ] as const) {
      flow.followHistory(history([...ids], position), false);
    }
    flow.followHistory(history([1, 2], 2), true);
    flow.followHistory(history([1, 2], 2), false);
    await Promise.resolve();
    expect([opened, asked]).toEqual([1, 1]);
  });

  it("asks when a protect is made, undone or redone, and on every change while one waits", async () => {
    const host = new FakeHost();
    let asked = 0;
    host.security = async () => {
      asked += 1;
      return host.now;
    };
    const flow = new ProtectFlow(host);
    await flow.refresh();
    flow.noteProtectionStep(2);
    flow.followHistory(history([1, 2], 2), false);
    const made = asked;
    host.now = { info: undefined, needsPassword: false, pending: "set" };
    await flow.refresh();
    flow.followHistory(history([1, 2, 3], 3), false);
    await Promise.resolve();
    const whileWaiting = asked;
    host.now = { info: undefined, needsPassword: false, pending: undefined };
    flow.followHistory(history([1, 2, 3], 1), false);
    await Promise.resolve();
    expect([made, whileWaiting, asked]).toEqual([2, 4, 5]);
  });
});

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

  it("says a wrong permissions password doesn't match when the desktop engine refuses it", async () => {
    const host = new FakeHost();
    host.now = { info: info({}, { modify: false }), needsPassword: true, pending: undefined };
    // The desktop's shell names the refusal's kind as the code and the engine's code as the message.
    host.authenticate = async () => {
      throw Object.assign(new Error("wrong-password"), { code: "edit-refused" });
    };
    const flow = new ProtectFlow(host);
    await flow.openRemove();
    expect(await flow.remove(OPEN)).toBe(false);
    expect(flow.getState().dialog).toMatchObject({ phase: "remove", wrong: "wrong", error: undefined });
    expect(errorCode(Object.assign(new Error("encryption-pdfa-conflict"), { code: "save-refused" }))).toBe(
      "encryption-pdfa-conflict",
    );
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

  it("opens Change protection first when Protect is asked for on a file that needs the permissions password", async () => {
    const host = new FakeHost();
    host.now = { info: info({}, { modify: false }), needsPassword: true, pending: undefined };
    const flow = new ProtectFlow(host);
    await flow.openProtect();
    expect(flow.getState().dialog).toMatchObject({ phase: "remove", purpose: "change", field: true });
  });

  it("starts Protect from the protect waiting for the save", async () => {
    const host = new FakeHost();
    const waiting = limits({ requireOpen: false, copy: false });
    host.now = { info: undefined, needsPassword: false, pending: "set", pendingChoices: waiting };
    const flow = new ProtectFlow(host);
    await flow.openProtect();
    expect(flow.getState().dialog).toMatchObject({ phase: "protect", change: true, choices: waiting });
  });

  it("lifts the limits with the permissions password, and says it was given", async () => {
    const host = new FakeHost();
    host.now = { info: info({}, { modify: false }), needsPassword: true, pending: undefined };
    const flow = new ProtectFlow(host);
    await flow.openPermit();
    const asked = flow.getState().dialog;
    expect(await flow.permit(OPEN)).toBe(false);
    expect(await flow.permit(OWNER)).toBe(true);
    expect([asked, flow.getState().dialog.phase, flow.getState().given]).toEqual([
      expect.objectContaining({ phase: "remove", purpose: "permit", field: true }),
      "closed",
      true,
    ]);
    await flow.openRemove();
    expect(flow.getState().dialog).toMatchObject({ purpose: "remove", given: true, field: false });
  });

  it("stays open while it protects and saves: Cancel can't call it back", async () => {
    const host = new FakeHost();
    let finish: (done: boolean) => void = () => undefined;
    host.protect = () => new Promise<boolean>((resolve) => (finish = resolve));
    const flow = new ProtectFlow(host);
    await flow.openProtect();
    const protecting = flow.protect({ open: OPEN, again: OPEN, permissions: "" }, false);
    flow.close();
    flow.choose({ requireOpen: false });
    const during = flow.getState().dialog;
    finish(true);
    await protecting;
    expect([during, flow.getState().dialog.phase]).toEqual([
      expect.objectContaining({ phase: "protect", busy: "protect", choices: DEFAULT_CHOICES }),
      "closed",
    ]);
  });
});
