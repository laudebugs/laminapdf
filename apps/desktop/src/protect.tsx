// File ▸ Protect document… and Remove protection… on the desktop (Paper G06): the web reader's
// dialogs, status-bar item and protection panel over the engine, which keeps the passwords while
// the document is open and checks the permissions password. A protect is one step of the shown
// document's edit session, saved at once (Protect and save); a removal is one step the next save
// writes. A password goes from a dialog's field to the engine in one call; the webview keeps none
// (its edit log drops a protect's, desktop-edits.ts).

import { type ToastQueue, useStoreState } from "@laminapdf/ui";
import {
  choicesOfPending,
  laterMessage,
  ProtectDialog,
  ProtectFlow,
  type ProtectionInfo,
  type ProtectionNow,
  ProtectionPanel,
  ProtectionStatus,
  type ProtectSignature,
  type ProtectState,
  RemoveProtectionDialog,
  setEncryptionOp,
} from "@laminapdf/ui/editing";
import { type ReactNode, useEffect, useMemo } from "react";
import type { DesktopEngine } from "./app.tsx";
import type { ProtectSaves } from "./saving.tsx";

/** The edit session's ops. */
type Ops = Parameters<DesktopEngine["viewer"]["edits"]["apply"]>[0];

/** What the engine's security call answers. */
interface SecurityJson {
  readonly info: ProtectionInfo | null;
  readonly forbidden: readonly ("comment" | "edit" | "organise" | "fill")[];
  readonly pending: "set" | "remove" | null;
  readonly needsPassword: boolean;
  readonly pendingProtection?: Parameters<typeof choicesOfPending>[0] | null;
}

/** The engine's answer as the flow reads it. */
function nowOf(json: unknown): ProtectionNow {
  const security = json as SecurityJson;
  const waiting = security.pendingProtection ?? undefined;
  return {
    info: security.info ?? undefined,
    needsPassword: security.needsPassword,
    pending: security.pending ?? undefined,
    forbidden: security.forbidden,
    ...(waiting === undefined ? {} : { pendingChoices: choicesOfPending(waiting) }),
  };
}

/** Takes the PDF/A claim out of the metadata: PDF/A forbids encryption. */
const CLAIM_OUT = [{ op: "removeConformanceClaims", args: { pdfa: true } }] as unknown as Ops;

/** The flow of the document `engine` shows, its calls refused while another one shows. */
function flowFor(engine: DesktopEngine, doc: number, saves: ProtectSaves, toasts: Pick<ToastQueue, "add">) {
  const { client, viewer } = engine;
  const shown = () => {
    if (client.current?.doc !== doc) {
      throw Object.assign(new Error("another document shows"), { code: "document-not-shown" });
    }
  };
  const flow: ProtectFlow = new ProtectFlow({
    security: async () => {
      shown();
      return nowOf(await client.documentSecurity());
    },
    // The engine names signatures by kind only: the panel says how many, and their kinds.
    signatures: async (): Promise<ProtectSignature[]> => {
      shown();
      const plan = await viewer.edits.plan({ mode: "fullRewrite", invalidateSignatures: true });
      return plan.signatures.map((s) => ({ kind: s.kind }));
    },
    claimsPdfa: async () => {
      shown();
      return (await client.properties()).metadata.pdfa !== undefined;
    },
    protect: async (options, how) => {
      shown();
      if (how.removeClaim) await viewer.edits.apply(CLAIM_OUT, laterMessage("protect.step.claim"));
      noteStep(
        flow,
        await viewer.edits.apply([setEncryptionOp(options)] as unknown as Ops, laterMessage("protect.step")),
      );
      // The step is made: a save that fails says so itself, and the step waits for the next one.
      await saves.save();
      return true;
    },
    protectCopy: async (options, how) => {
      shown();
      const ops = [...(how.removeClaim ? CLAIM_OUT : []), setEncryptionOp(options)];
      return saves.copyWith(ops);
    },
    authenticate: async (password) => {
      shown();
      const { forbidden } = (await client.authenticateOwner(password)) as SecurityJson;
      // The permissions password lifts the limits: the tools they disabled come back.
      viewer.edits.permit(forbidden);
    },
    remove: async () => {
      shown();
      noteStep(
        flow,
        await viewer.edits.apply([{ op: "removeEncryption", args: {} }] as unknown as Ops, laterMessage("remove.step")),
      );
      toasts.add({ message: laterMessage("remove.toast") });
    },
  });
  return flow;
}

/** Tells `flow` the newest done step of `result`'s history changed the protection. */
function noteStep(
  flow: ProtectFlow,
  result: { readonly history: { readonly steps: readonly { readonly id: number }[]; readonly position: number } },
): void {
  const step = result.history.steps[result.history.position - 1];
  if (step !== undefined) flow.noteProtectionStep(step.id);
}

/**
 * The `security.protect` and `security.remove-protection` handlers, their dialogs, the status
 * bar's security item and the protection panel for the inspector.
 * @param engine - The window's engine, or `undefined` in a browser (no handler then).
 */
export function useProtect(
  engine: DesktopEngine | undefined,
  saves: ProtectSaves | undefined,
  toasts: ToastQueue,
): {
  readonly actions: Readonly<Record<string, () => void>>;
  readonly dialog: ReactNode;
  readonly status: ReactNode;
  readonly inspector: ReactNode;
} {
  const doc = engine?.client.current?.doc;
  const flow = useMemo(
    () =>
      engine === undefined || saves === undefined || doc === undefined
        ? undefined
        : flowFor(engine, doc, saves, toasts),
    [engine, saves, doc, toasts],
  );
  const state = useStoreState(flow ?? IDLE, (s) => s);
  const history = useStoreState(engine?.viewer.edits ?? IDLE, (s) => s?.history);
  const saving = useStoreState(engine?.viewer.edits ?? IDLE, (s) => s?.saving === true);
  // A new document: read how it is protected.
  useEffect(() => {
    if (flow !== undefined) void flow.refresh();
  }, [flow]);
  // The history moved: read it again only when it can have changed (ProtectFlow.followHistory),
  // so an ordinary edit to a file that isn't protected asks the engine nothing.
  useEffect(() => {
    if (flow !== undefined && history !== undefined) flow.followHistory(history, saving);
  }, [flow, history, saving]);
  // What the file's limits forbid, as last read, gates the edit session's tools.
  const forbidden = state?.now?.forbidden;
  useEffect(() => {
    if (engine !== undefined && forbidden !== undefined)
      engine.viewer.edits.permit(forbidden as SecurityJson["forbidden"]);
  }, [engine, forbidden]);
  const protectedNow = state?.now?.info !== undefined;
  const limited = (state?.now?.forbidden?.length ?? 0) > 0;
  const actions = useMemo(
    (): Readonly<Record<string, () => void>> =>
      flow === undefined
        ? {}
        : {
            "security.protect": () => void flow.openProtect(),
            ...(protectedNow ? { "security.remove-protection": () => void flow.openRemove() } : {}),
            ...(limited ? { "security.enter-permissions-password": () => void flow.openPermit() } : {}),
          },
    [flow, protectedNow, limited],
  );
  if (flow === undefined || state === undefined) return { actions, dialog: null, status: null, inspector: null };
  return { actions, ...parts(flow, state, engine?.client.current?.name ?? "") };
}

/** The dialogs, the status-bar item and the panel over `flow`'s `state`. */
function parts(flow: ProtectFlow, state: ProtectState, fileName: string) {
  const { dialog } = state;
  return {
    dialog: (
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
    ),
    status: (
      <ProtectionStatus
        now={state.now}
        given={state.given}
        expanded={state.panelOpen}
        onPress={() => (state.panelOpen ? flow.closePanel() : flow.openPanel())}
      />
    ),
    inspector: state.panelOpen ? (
      <ProtectionPanel
        now={state.now}
        given={state.given}
        isOpen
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
    ) : null,
  };
}

/** A store with nothing to hear, while no engine or document is there. */
const IDLE = { getState: (): undefined => undefined, subscribe: () => () => undefined };
