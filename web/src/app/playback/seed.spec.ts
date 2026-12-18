import { parseSeed, randomSeed } from './seed';

describe('parseSeed', () => {
  it('accepts every 64-bit number', () => {
    expect(parseSeed('0')).toBe(0n);
    expect(parseSeed(' 42 ')).toBe(42n);
    expect(parseSeed('18446744073709551615')).toBe(18446744073709551615n);
  });

  it('rejects everything else', () => {
    for (const text of ['', ' ', '-1', '1.5', '1e3', '0x10', 'abc', '18446744073709551616']) {
      expect(parseSeed(text), text).toBeNull();
    }
  });
});

it('randomSeed returns valid seeds', () => {
  const seed = randomSeed();
  expect(parseSeed(seed.toString())).toBe(seed);
});
