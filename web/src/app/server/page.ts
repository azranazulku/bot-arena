/** What the part of the address after `#` refers to. */
export type Page =
  | { readonly kind: 'playground' | 'ladder' | 'bots' }
  | { readonly kind: 'matches'; readonly bot: number | null }
  | { readonly kind: 'match'; readonly id: number };

/** Reads the address. Unknown ones lead to the playground. */
export function parsePage(hash: string): Page {
  if (hash === '#/ladder') return { kind: 'ladder' };
  if (hash === '#/bots') return { kind: 'bots' };
  if (hash === '#/matches') return { kind: 'matches', bot: null };
  const bot = /^#\/bots\/(\d{1,15})\/matches$/.exec(hash);
  if (bot) return { kind: 'matches', bot: Number(bot[1]) };
  const match = /^#\/matches\/(\d{1,15})$/.exec(hash);
  if (match) return { kind: 'match', id: Number(match[1]) };
  return { kind: 'playground' };
}
