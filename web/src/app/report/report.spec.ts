import { frame } from '../engine/testing';
import { collectLog, summarize } from './report';

describe('collectLog', () => {
  const frames = [
    frame(0),
    frame(1, { log: 'one' }, { log: 'other bot' }),
    frame(2),
    frame(3, { log: 'three' }),
    frame(4, { log: 'four' }),
  ];

  it('returns the entries up to the shown turn', () => {
    expect(collectLog(frames, 0, 3, 10)).toEqual([
      { turn: 1, text: 'one' },
      { turn: 3, text: 'three' },
    ]);
    expect(collectLog(frames, 1, 4, 10)).toEqual([{ turn: 1, text: 'other bot' }]);
    expect(collectLog([], 0, 0, 10)).toEqual([]);
  });

  it('keeps only the latest entries', () => {
    expect(collectLog(frames, 0, 4, 2).map((entry) => entry.turn)).toEqual([3, 4]);
  });
});

it('summarize counts what a player did', () => {
  const frames = [
    frame(0),
    frame(1, { action: 1, x: 4 }),
    // Blocked: the action is a move, but the tank stays where it is.
    frame(2, { action: 1, x: 4 }),
    frame(3, { action: 5, x: 4 }),
    frame(4, { action: 4, x: 4, shot: { x: 9, y: 3, hit: false } }),
    frame(5, { action: 4, x: 4, shot: { x: 8, y: 3, hit: true }, health: 2, crash: 'oops' }),
  ];
  expect(summarize(frames, 0)).toEqual({
    health: 2,
    shots: 2,
    hits: 1,
    tilesMoved: 1,
    scans: 1,
    crash: 'oops',
  });
});
