import { Bot } from './bot';

/** Largest ELF file the engine accepts. */
export const MAX_BOT_SIZE = 256 * 1024;

/**
 * Turns a file chosen by the user into a bot. The size is checked before anything is read;
 * then `check`, the engine's ELF loader, decides. Throws an error that says what is wrong.
 */
export async function readBotFile(
  file: File,
  check: (program: Uint8Array) => Promise<string | null>,
): Promise<Bot> {
  if (file.size > MAX_BOT_SIZE) throw new Error('the file is larger than 256 KiB');
  let program: Uint8Array<ArrayBuffer>;
  try {
    program = new Uint8Array(await file.arrayBuffer());
  } catch {
    throw new Error('the file could not be read');
  }
  const problem = await check(program);
  if (problem !== null) throw new Error(problem);
  return { name: file.name.replace(/\.elf$/i, '') || 'unnamed', load: async () => program };
}
