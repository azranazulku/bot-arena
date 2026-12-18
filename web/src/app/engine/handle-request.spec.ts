import { Engine, handleRequest } from './handle-request';
import { WorkerMessage, WorkerRequest } from './protocol';

/** An engine whose match lasts `turns` turns. */
function fakeEngine(turns: number) {
  let openFrames = 0;
  const makeFrame = (turn: number) => {
    openFrames++;
    return {
      turn,
      tank: (player: number) => new Uint8Array([player, 5, 2, 3]),
      action: () => (turn ? 4 : undefined),
      log: () => 'hi',
      fuelLeft: () => (turn ? 10 : undefined),
      shot: (player: number) => (player ? undefined : new Uint8Array([9, 5, 1])),
      crash: () => undefined,
      visible: () => new Uint8Array(1024),
      free: () => openFrames--,
    };
  };
  class BrowserMatch {
    private turn = 0;
    walls = () => new Uint8Array(1024);
    current = () => makeFrame(0);
    step = () => (this.turn < turns ? makeFrame(++this.turn) : undefined);
    outcome = () => 1;
    replay = () => new Uint8Array([1, 2]);
  }
  class BrowserReplay extends BrowserMatch {
    constructor(file: Uint8Array) {
      super();
      if (file.length === 0) throw new Error('not a replay');
    }
    override replay = () => {
      throw new Error('a replay has no such method');
    };
  }
  const checkBot = (file: Uint8Array) => {
    if (file.length === 0) throw new Error('the file is truncated');
  };
  return {
    engine: { BrowserMatch, BrowserReplay, checkBot } as unknown as Engine,
    open: () => openFrames,
  };
}

function answers(engine: Engine, request: Partial<WorkerRequest>): WorkerMessage[] {
  const messages: WorkerMessage[] = [];
  handleRequest(engine, request as WorkerRequest, (message) => messages.push(message));
  return messages;
}

describe('handleRequest', () => {
  const bots: [Uint8Array, Uint8Array] = [new Uint8Array(1), new Uint8Array(1)];

  it('sends every turn once and in order', () => {
    const { engine, open } = fakeEngine(45);
    const messages = answers(engine, { kind: 'play', bots, seed: 1n });
    const frames = messages.flatMap((message) => (message.kind === 'frames' ? message.frames : []));
    expect(frames.map(({ turn }) => turn)).toEqual(Array.from({ length: 45 }, (_, i) => i + 1));
    expect(messages[0].kind).toBe('started');
    expect(messages[messages.length - 1]).toEqual({
      kind: 'finished',
      outcome: 1,
      replay: new Uint8Array([1, 2]),
    });
    expect(open()).toBe(0);
  });

  it('plays a replay and returns the same file', () => {
    const file = new Uint8Array([7, 8]);
    const { engine, open } = fakeEngine(3);
    const messages = answers(engine, { kind: 'watch', file });
    expect(messages.map(({ kind }) => kind)).toEqual(['started', 'frames', 'finished']);
    expect(messages[2]).toEqual({ kind: 'finished', outcome: 1, replay: file });
    expect(open()).toBe(0);
    expect(answers(engine, { kind: 'watch', file: new Uint8Array() })).toEqual([
      { kind: 'failed', reason: 'not a replay' },
    ]);
  });

  it('converts frames to plain values', () => {
    const [started, turns] = answers(fakeEngine(1).engine, { kind: 'play', bots, seed: 1n });
    if (started.kind !== 'started' || turns.kind !== 'frames') throw new Error('wrong order');
    expect(started.frame.players[0]).toMatchObject({ action: null, fuelLeft: null });
    expect(turns.frames[0].players[0]).toMatchObject({
      x: 0,
      y: 5,
      direction: 2,
      health: 3,
      action: 4,
      fuelLeft: 10,
      shot: { x: 9, y: 5, hit: true },
      crash: null,
    });
    expect(turns.frames[0].players[1].shot).toBeNull();
  });

  it('answers checks', () => {
    const { engine } = fakeEngine(0);
    expect(answers(engine, { kind: 'check', file: new Uint8Array(1) })).toEqual([
      { kind: 'checked' },
    ]);
    expect(answers(engine, { kind: 'check', file: new Uint8Array(0) })).toEqual([
      { kind: 'failed', reason: 'the file is truncated' },
    ]);
  });
});
