import hunter from '../../../generated/bots/hunter.elf';
import sniper from '../../../generated/bots/sniper.elf';
import spinner from '../../../generated/bots/spinner.elf';
import wanderer from '../../../generated/bots/wanderer.elf';
import { Bot } from './bot';

export const HUNTER = builtIn('hunter', hunter);
export const SNIPER = builtIn('sniper', sniper);
export const SPINNER = builtIn('spinner', spinner);
export const WANDERER = builtIn('wanderer', wanderer);

export const BUILT_IN_BOTS: readonly Bot[] = [HUNTER, SNIPER, SPINNER, WANDERER];

function builtIn(name: string, url: string): Bot {
  return {
    name,
    async load() {
      const response = await fetch(new URL(url, document.baseURI));
      if (!response.ok) throw new Error(`the bot ${name} could not be downloaded`);
      return new Uint8Array(await response.arrayBuffer());
    },
  };
}
