// What a fill does with a static XFA form's own copy of the answers (E8 plan §2.4): the first fill
// takes the XFA part out, so Acrobat shows the answers too. Taking it out changes the form's
// structure (bit 4), so where the file's limits forbid that but allow filling (bit 9) the part
// stays, and the person is told once that Acrobat may show the old values.

/** Where the fill stands. */
export interface XfaFill {
  /** The form's XFA part: `static` is the only one a fill takes out. */
  readonly xfa: "dynamic" | "static" | "signed" | "removed" | undefined;
  /** A fill that takes the part out is applying. */
  readonly applying: boolean;
  /** A removal was asked for and refused: later fills leave the part in. */
  readonly refused: boolean;
  /** The file's limits forbid changing its content (bit 4). */
  readonly forbidsEdit: boolean;
  /** The note was shown for this document. */
  readonly noted: boolean;
}

/** Whether this fill takes the XFA part out, and whether the note shows now. */
export function xfaChoice(fill: XfaFill): { readonly remove: boolean; readonly note: boolean } {
  const wanted = fill.xfa === "static" && !fill.applying && !fill.refused;
  return { remove: wanted && !fill.forbidsEdit, note: wanted && fill.forbidsEdit && !fill.noted };
}
