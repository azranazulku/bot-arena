const MAX_SEED = 2n ** 64n - 1n;

/** Parses a match seed, a whole number from 0 to 2^64 - 1. Returns null if invalid. */
export function parseSeed(text: string): bigint | null {
  const digits = text.trim();
  if (!/^\d{1,20}$/.test(digits)) return null;
  const seed = BigInt(digits);
  return seed <= MAX_SEED ? seed : null;
}

/** Returns a random seed that is short enough to read out or type. */
export function randomSeed(): bigint {
  return BigInt(crypto.getRandomValues(new Uint32Array(1))[0]);
}
