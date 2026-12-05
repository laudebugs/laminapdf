// The shape of a mode's command handlers, which the app merges into the commands it registers.

/** Command handlers by command ID; a handler that takes arguments reads them as `unknown`. */
export type CommandHandlers = Readonly<Record<string, (args?: unknown) => void>>;
