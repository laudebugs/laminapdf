/** The longest excerpt of a text a message or the inspector shows. */
const EXCERPT = 80;

/** The start of `text`, for a message or a panel that names it. */
export function excerptOf(text: string): string {
  return text.length > EXCERPT ? `${text.slice(0, EXCERPT)}…` : text;
}
