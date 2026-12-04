// Comment files dropped on the window (Paper C06): an .xfdf or .fdf file opens Import. A drop is
// told by its first file's name, which is all the page can know before reading it; every other
// drop is left to the browser, as before.

/** A comment file's format from its name: `XFDF` or `FDF`; none for any other name. */
export function commentsFormat(name: string): "XFDF" | "FDF" | undefined {
  const extension = /\.(x?fdf)$/i.exec(name)?.[1]?.toUpperCase();
  return extension as "XFDF" | "FDF" | undefined;
}

/** Whether a drop carries comments to import, as its first file's name says. */
export function carriesComments(data: DataTransfer | null): data is DataTransfer {
  return commentsFormat(data?.files[0]?.name ?? "") !== undefined;
}

/**
 * Listens on `target` for a comment file dropped on it, which `take` gets while the transfer can
 * still be read. A drop that something nearer already took, such as the Attachments tab's drop
 * zone, is left alone. A file's name can't be read while it is dragged, so every file drag is let
 * over the window; `take` returning false leaves the drop to the browser. Returns the
 * unsubscribe.
 */
export function listenForCommentFiles(target: EventTarget, take: (data: DataTransfer) => boolean): () => void {
  const over = (event: Event) => {
    if ((event as DragEvent).dataTransfer?.types.includes("Files") === true) event.preventDefault();
  };
  const drop = (event: Event) => {
    const { dataTransfer, defaultPrevented } = event as DragEvent;
    if (!defaultPrevented && carriesComments(dataTransfer) && take(dataTransfer)) event.preventDefault();
  };
  target.addEventListener("dragover", over);
  target.addEventListener("drop", drop);
  return () => {
    target.removeEventListener("dragover", over);
    target.removeEventListener("drop", drop);
  };
}
