import { TestBed } from '@angular/core/testing';
import { CREATE_WORKER, MatchRunner, TIME_LIMIT_MS } from './match-runner';
import { FakeWorker, frame } from './testing';

describe('MatchRunner', () => {
  const bots: [Uint8Array, Uint8Array] = [new Uint8Array([1]), new Uint8Array([2])];
  let workers: FakeWorker[];
  let runner: MatchRunner;

  beforeEach(() => {
    vi.useFakeTimers();
    workers = [];
    const create = () => {
      workers.push(new FakeWorker());
      return workers[workers.length - 1] as unknown as Worker;
    };
    TestBed.configureTestingModule({ providers: [{ provide: CREATE_WORKER, useValue: create }] });
    runner = TestBed.inject(MatchRunner);
  });

  afterEach(() => vi.useRealTimers());

  it('collects the turns of a match as they arrive', () => {
    runner.start(bots, 7n);
    expect(workers[0].requests).toEqual([
      expect.objectContaining({ kind: 'play', bots, seed: 7n }),
    ]);
    expect(runner.status()).toBe('running');

    workers[0].send({ kind: 'started', walls: new Uint8Array(1024), frame: frame(0) });
    workers[0].send({ kind: 'frames', frames: [frame(1), frame(2)] });
    workers[0].send({ kind: 'frames', frames: [frame(3)] });
    expect(runner.frames().map(({ turn }) => turn)).toEqual([0, 1, 2, 3]);
    expect(runner.status()).toBe('running');

    const replay = new Uint8Array([9]);
    workers[0].send({ kind: 'finished', outcome: 2, replay });
    expect(runner.status()).toBe('finished');
    expect(runner.outcome()).toBe(2);
    expect(runner.replay()).toBe(replay);
    expect(workers[0].terminated).toBe(true);
  });

  it('stops a match that takes too long', () => {
    runner.start(bots, 1n);
    vi.advanceTimersByTime(TIME_LIMIT_MS - 1);
    expect(runner.status()).toBe('running');
    vi.advanceTimersByTime(1);
    expect(runner.status()).toBe('failed');
    expect(runner.error()).toContain('60 seconds');
    expect(workers[0].terminated).toBe(true);
  });

  it('drops a running match when another one starts', () => {
    runner.start(bots, 1n);
    workers[0].send({ kind: 'started', walls: new Uint8Array(1024), frame: frame(0) });
    runner.start(bots, 2n);
    expect(workers[0].terminated).toBe(true);
    workers[0].send({ kind: 'frames', frames: [frame(1)] });
    expect(runner.frames()).toEqual([]);

    // The time limit of the first match does not affect the second one.
    vi.advanceTimersByTime(TIME_LIMIT_MS - 1);
    expect(runner.status()).toBe('running');
  });

  it('reports errors', () => {
    runner.start(bots, 1n);
    workers[0].send({ kind: 'failed', reason: 'not an ELF file' });
    expect(runner.status()).toBe('failed');
    expect(runner.error()).toBe('not an ELF file');

    runner.start(bots, 1n);
    expect(runner.error()).toBe('');
    workers[1].onerror!();
    expect(runner.status()).toBe('failed');
  });

  it('checks a bot without affecting the match', async () => {
    runner.start(bots, 1n);
    const good = runner.check(new Uint8Array([1]));
    workers[1].send({ kind: 'checked' });
    expect(await good).toBeNull();
    expect(workers[1].terminated).toBe(true);

    const bad = runner.check(new Uint8Array([2]));
    workers[2].send({ kind: 'failed', reason: 'the file is truncated' });
    expect(await bad).toBe('the file is truncated');
    expect(runner.status()).toBe('running');
  });
});
