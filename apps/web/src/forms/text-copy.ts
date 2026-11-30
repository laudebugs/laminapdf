// The copy of the open document that lays out text, which new appearances are drawn in: made once, at
// the first change, and tried again when it fails.

import type { ViewerClient } from "@laminapdf/viewer";

/** One document's text copy; `text` also loads the text module, for fonts given by their bytes. */
export class TextCopy {
  readonly #client: () => ViewerClient | undefined;
  readonly #text: boolean;
  #made: Promise<void> | undefined;

  constructor(client: () => ViewerClient | undefined, text: boolean) {
    this.#client = client;
    this.#text = text;
  }

  /** Resolves once the document is in the copy. */
  ready(): Promise<void> {
    const client = this.#client();
    if (client === undefined) return Promise.reject(new Error("no document to make a text copy of"));
    this.#made ??= client.editInTextCopy({ text: this.#text }).catch((e: unknown) => {
      this.#made = undefined;
      throw e;
    });
    return this.#made;
  }
}
