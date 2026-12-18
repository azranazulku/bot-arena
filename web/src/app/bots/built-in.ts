import hunter from '../../../generated/bots/hunter.elf';
import spinner from '../../../generated/bots/spinner.elf';
import wanderer from '../../../generated/bots/wanderer.elf';

export interface BuiltInBot {
  readonly name: string;
  readonly description: string;
  readonly url: string;
}

export const BUILT_IN_BOTS: readonly BuiltInBot[] = [
  { name: 'hunter', description: 'Searches for the enemy and attacks from the side', url: hunter },
  { name: 'spinner', description: 'Turns left until it sees the enemy', url: spinner },
  { name: 'wanderer', description: 'Drives around at random', url: wanderer },
];

/** Downloads the program of a built-in bot. */
export async function loadBuiltIn(bot: BuiltInBot): Promise<Uint8Array> {
  const response = await fetch(new URL(bot.url, document.baseURI));
  if (!response.ok) throw new Error(`${bot.name} could not be loaded`);
  return new Uint8Array(await response.arrayBuffer());
}
