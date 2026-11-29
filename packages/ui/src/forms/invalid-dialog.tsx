// The question before a save or a close with answers the form refused (Paper P02): they were never
// kept, so saving or closing would drop them. Go to field leaves the file as it is and focuses the
// first; the other answer goes on without them.

import type { ReactNode } from "react";
import { laterCountMessage, laterList, laterMessage } from "../later-messages.js";
import { QuestionDialog } from "../overlays/question-dialog.js";

/** Props of `InvalidEntriesDialog`. */
export interface InvalidEntriesDialogProps {
  /** The fields with a refused entry, by name, and what is about to happen; undefined while nothing is asked. */
  readonly question: { readonly names: readonly string[]; readonly purpose: "save" | "close" } | undefined;
  /** The answer: `true` to go on without the answers, `false` for Go to field. */
  readonly onAnswer: (yes: boolean) => void;
}

/** "1 answer isn’t valid and won’t be saved: Earliest visit date." with Go to field and the way on. */
export function InvalidEntriesDialog({ question, onAnswer }: InvalidEntriesDialogProps): ReactNode {
  const names = question?.names ?? [];
  const saving = question?.purpose !== "close";
  return (
    <QuestionDialog
      open={question !== undefined}
      title={laterMessage(saving ? "form.invalid.title.save" : "form.invalid.title.close")}
      description={laterCountMessage(
        names.length,
        { one: "form.invalid.body.one", many: "form.invalid.body.many" },
        { names: laterList(names) },
      )}
      no={laterMessage("form.invalid.go")}
      yes={laterMessage(saving ? "form.invalid.save" : "form.invalid.close")}
      yesVariant="danger-filled"
      onAnswer={onAnswer}
    />
  );
}
