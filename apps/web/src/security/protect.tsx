// Protect document… and Remove protection… in the reader (Paper G06): the flow over the document
// worker, the two dialogs, the status bar's security item and the protection panel docked in the
// inspector (a sheet on a phone). A protect is one step of the edit session, saved at once;
// removing the protection is one step too, which the next save writes. The passwords go from a
// dialog's field to the worker in one call and stay there: the page keeps none (its edit log
// drops a protect's, see @laminapdf/viewer's edit log), and nothing here logs or shows them.

import type { Op } from "@laminapdf/sdk";
import { type ModeRegistry, type ShellLayout, type ToastQueue, usePhone, useStoreState } from "@laminapdf/ui";
import {
  choicesOfPending,
  laterMessage,
  ProtectDialog,
  ProtectFlow,
  type ProtectionInfo,
  ProtectionPanel,
  ProtectionStatus,
  type ProtectOptions,
  type ProtectSignature,
  RemoveProtectionDialog,
  setEncryptionOp,
} from "@laminapdf/ui/editing";
import { authenticateOwner, documentSecurity, type EditHistory, signatureNames, type Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect } from "react";
import { forbidden } from "../edit-toasts.ts";
import type { SaveFlow } from "../save-flow.ts";
import type { Engine } from "../session.ts";
import { PROTECTION_PANEL } from "./inspector-id.ts";

/** The mode a protect runs in: it changes the file, which Read mode never does (§8.11). */
const EDIT = "edit";

/** One flow per document view. */
const flows = new WeakMap<Viewer, ProtectFlow>();

/** A signature's day in the catalogue's words: "29 Oct 2026". */
function dayText(iso: string | undefined): string | undefined {
  if (iso === undefined) return undefined;
  const date = new Date(`${iso}T12:00:00Z`);
  if (Number.isNaN(date.getTime())) return undefined;
  return date.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
}

/** The signatures a full rewrite of `viewer`'s document removes, named as the file names them. */
async function signaturesOf(engine: Engine, viewer: Viewer): Promise<ProtectSignature[]> {
  const plan = await viewer.edits.plan({ mode: "fullRewrite", invalidateSignatures: true });
  if (plan.signatures.length === 0) return [];
  const { client } = await engine.view();
  const fields = plan.signatures.flatMap((s) => (s.field === undefined ? [] : [s.field]));
  const names = await signatureNames(client, fields).catch(() => []);
  return plan.signatures.map((s) => {
    const named = names.find((n) => n.field === s.field);
    const date = dayText(named?.date);
    return {
      kind: s.kind,
      ...(named?.signer === undefined ? {} : { signer: named.signer }),
      ...(named?.fieldName === undefined ? {} : { field: named.fieldName }),
      ...(date === undefined ? {} : { date }),
    };
  });
}

/** Takes the PDF/A claim out of the metadata: PDF/A forbids encryption. */
const CLAIM_OUT = { op: "removeConformanceClaims", args: { pdfa: true } } as Op;

/** The ops of a protect: the PDF/A claim out first when asked, then the encryption. */
function protectOps(options: ProtectOptions, removeClaim: boolean): Op[] {
  return [...(removeClaim ? [CLAIM_OUT] : []), setEncryptionOp(options) as Op];
}

/** Tells `flow` the newest done step of `history` changed the protection. */
function noteStep(flow: ProtectFlow, history: EditHistory): void {
  const step = history.steps[history.position - 1];
  if (step !== undefined) flow.noteProtectionStep(step.id);
}

/** The flow of the document `viewer` shows, made on first use; it reads the protection again as the history moves. */
export function protectFlow(engine: Engine, viewer: Viewer, saving: SaveFlow, toasts: Pick<ToastQueue, "add">) {
  const known = flows.get(viewer);
  if (known !== undefined) return known;
  const flow = new ProtectFlow({
    security: async () => {
      const { client } = await engine.view();
      const now = await documentSecurity(client);
      return {
        info: now.info as ProtectionInfo | undefined,
        needsPassword: now.needsPassword,
        pending: now.pending,
        forbidden: now.forbidden,
        ...(now.pendingProtection === undefined ? {} : { pendingChoices: choicesOfPending(now.pendingProtection) }),
      };
    },
    signatures: () => signaturesOf(engine, viewer),
    claimsPdfa: async () => (await (await engine.view()).client.metadata()).pdfa !== undefined,
    protect: async (options, how) => {
      // Two steps: the claim's removal is an edit of the metadata, the protect a change of protection.
      if (how.removeClaim) await viewer.edits.apply([CLAIM_OUT], laterMessage("protect.step.claim"));
      const made = await viewer.edits.apply([setEncryptionOp(options) as Op], laterMessage("protect.step"));
      noteStep(flow, made.history);
      // The step is made: the save that follows asks nothing the dialog didn't, and shows its own
      // failure (with Try again) if it can't write the file.
      await saving.save("save", how.signed);
      return true;
    },
    protectCopy: async (options, how) => {
      const signatures = (await viewer.edits.plan({ mode: "fullRewrite", invalidateSignatures: true })).signatures;
      return saving.copyWith(protectOps(options, how.removeClaim), signatures, true);
    },
    authenticate: async (password) => {
      const { forbidden } = await authenticateOwner((await engine.view()).client, password);
      // The permissions password lifts the limits: the tools they disabled come back.
      viewer.edits.permit(forbidden);
    },
    remove: async () => {
      const made = await viewer.edits.apply([{ op: "removeEncryption", args: {} } as Op], laterMessage("remove.step"));
      noteStep(flow, made.history);
      toasts.add({ message: laterMessage("remove.toast") });
    },
  });
  flows.set(viewer, flow);
  void flow.refresh();
  // An edit the file's limits forbid (a gesture no disabled tool stopped): say so, with the way to
  // lift them.
  viewer.edits.onFailed((failure) => {
    if (!forbidden(failure.error)) return;
    toasts.add({
      message: laterMessage("edit.forbidden.refused"),
      action: { label: laterMessage("permit.open"), onPress: () => void flow.openPermit() },
    });
  });
  // The protection is read again only when it can have changed (ProtectFlow.followHistory): an
  // ordinary edit to a file that isn't protected asks the worker nothing, so Edit mode's own reads
  // of what a step changed never wait behind it.
  let last = "";
  viewer.edits.subscribe(() => {
    const { history, saving: writing } = viewer.edits.getState();
    const now = `${history.position}:${history.unsaved}:${writing}:${history.steps.length}`;
    if (now === last) return;
    last = now;
    flow.followHistory(history, writing);
  });
  return flow;
}

/**
 * The handlers of `security.protect`, while the file is protected `security.remove-protection`,
 * and while its limits bind whoever opened it `security.enter-permissions-password`.
 */
export function protectActions(
  flow: ProtectFlow,
  modes: ModeRegistry,
  now: { readonly protectedNow: boolean; readonly limited: boolean },
): Partial<
  Record<"security.protect" | "security.remove-protection" | "security.enter-permissions-password", () => void>
> {
  // From Read mode they move to Edit first: they change the file (§8.11).
  const toEdit = () => {
    const { current, modes: all } = modes.getState();
    if (current !== EDIT && all.some((m) => m.id === EDIT)) modes.switchTo(EDIT);
  };
  return {
    "security.protect": () => {
      toEdit();
      void flow.openProtect();
    },
    // Lifting the limits changes nothing in the file: it stays in the mode it is in.
    ...(now.limited ? { "security.enter-permissions-password": () => void flow.openPermit() } : {}),
    ...(now.protectedNow
      ? {
          "security.remove-protection": () => {
            toEdit();
            void flow.openRemove();
          },
        }
      : {}),
  };
}

/** Props of `ProtectEditing`. */
export interface ProtectEditingProps {
  readonly flow: ProtectFlow;
}

/** The two dialogs. */
export function ProtectEditing({ flow }: ProtectEditingProps): ReactNode {
  const dialog = useStoreState(flow, (s) => s.dialog);
  return (
    <>
      <ProtectDialog
        state={dialog.phase === "protect" ? dialog : undefined}
        onChoose={(next) => flow.choose(next)}
        onProtect={(passwords, copy) => void flow.protect(passwords, copy)}
        onClose={() => flow.close()}
      />
      <RemoveProtectionDialog
        state={dialog.phase === "remove" ? dialog : undefined}
        onRemove={(password) => void flow.remove(password)}
        onChange={(password) => void flow.change(password)}
        onPermit={(password) => void flow.permit(password)}
        onClose={() => flow.close()}
      />
    </>
  );
}

/** The status bar's security item: it opens the panel, docked beside the page (a sheet on a phone). */
export function ProtectStatusItem(props: {
  readonly flow: ProtectFlow;
  readonly layout: ShellLayout;
  readonly fileName: string;
}): ReactNode {
  const { flow, layout } = props;
  const now = useStoreState(flow, (s) => s.now);
  const given = useStoreState(flow, (s) => s.given);
  const open = useStoreState(flow, (s) => s.panelOpen);
  const phone = usePhone();
  const docked = open && !phone;
  useEffect(() => {
    const holds = layout.getState().inspector?.id === PROTECTION_PANEL;
    if (docked && !holds) layout.openInspector({ id: PROTECTION_PANEL, selection: false });
    if (!docked && holds) layout.closeInspector();
  }, [docked, layout]);
  // The inspector closed some other way (another panel took it): the panel is hidden too.
  const holder = useStoreState(layout, (s) => s.inspector?.id);
  useEffect(() => {
    if (holder !== PROTECTION_PANEL && flow.getState().panelOpen && !phone) flow.closePanel();
  }, [holder, flow, phone]);
  return (
    <>
      <ProtectionStatus
        now={now}
        given={given}
        expanded={open}
        onPress={() => (open ? flow.closePanel() : flow.openPanel())}
      />
      {phone ? <ProtectionDock flow={flow} fileName={props.fileName} /> : null}
    </>
  );
}

/** The protection panel, while the inspector holds it (or as a sheet on a phone). */
export function ProtectionDock(props: { readonly flow: ProtectFlow; readonly fileName: string }): ReactNode {
  const { flow, fileName } = props;
  const now = useStoreState(flow, (s) => s.now);
  const given = useStoreState(flow, (s) => s.given);
  const open = useStoreState(flow, (s) => s.panelOpen);
  return (
    <ProtectionPanel
      now={now}
      given={given}
      isOpen={open}
      fileName={fileName}
      onChange={() => {
        flow.closePanel();
        void flow.openProtect();
      }}
      onRemove={() => {
        flow.closePanel();
        void flow.openRemove();
      }}
      onPermit={() => {
        flow.closePanel();
        void flow.openPermit();
      }}
      onClose={() => flow.closePanel()}
    />
  );
}
