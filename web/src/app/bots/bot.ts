/** A bot that can be chosen for a match. */
export interface Bot {
  /** May come from a file name: only ever show it as plain text. */
  readonly name: string;
  /** Returns the bot's ELF file. */
  load(): Promise<Uint8Array<ArrayBuffer>>;
}
