import { TestBed } from '@angular/core/testing';
import { CREATE_WORKER, MatchRunner } from '../engine/match-runner';
import { FakeWorker, frame } from '../engine/testing';
import { Playback } from './playback';

describe('Playback', () => {
  const bots: [Uint8Array, Uint8Array] = [new Uint8Array(), new Uint8Array()];
  let worker: FakeWorker;
  let runner: MatchRunner;
  let playback: Playback;

  const start = (turns: number) => {
    runner.start(bots, 1n);
    worker.send({ kind: 'started', walls: new Uint8Array(1024), frame: frame(0) });
    const frames = Array.from({ length: turns }, (_, index) => frame(index + 1));
    worker.send({ kind: 'frames', frames });
  };
  const finish = () => worker.send({ kind: 'finished', outcome: 0, replay: new Uint8Array() });
  const wait = (milliseconds: number) => {
    TestBed.tick();
    vi.advanceTimersByTime(milliseconds);
  };

  beforeEach(() => {
    vi.useFakeTimers();
    const create = () => (worker = new FakeWorker()) as unknown as Worker;
    TestBed.configureTestingModule({ providers: [{ provide: CREATE_WORKER, useValue: create }] });
    runner = TestBed.inject(MatchRunner);
    playback = TestBed.inject(Playback);
  });

  afterEach(() => vi.useRealTimers());

  it('shows nothing before the first match', () => {
    expect(playback.frame()).toBeNull();
    expect(playback.turn()).toBe(0);
  });

  it('steps and seeks within the match', () => {
    start(3);
    playback.step(1);
    expect(playback.frame()?.turn).toBe(1);
    playback.step(-5);
    expect(playback.turn()).toBe(0);
    playback.seek(99);
    expect(playback.turn()).toBe(3);
  });

  it('plays at the chosen speed and stops at the end', () => {
    start(3);
    finish();
    playback.speed.set(10);
    playback.toggle();
    wait(200);
    expect(playback.turn()).toBe(2);
    wait(1000);
    expect(playback.turn()).toBe(3);
    expect(playback.isPlaying()).toBe(false);

    // Playing again starts over.
    playback.toggle();
    expect(playback.turn()).toBe(0);
    expect(playback.isPlaying()).toBe(true);
  });

  it('waits for turns that are still being computed', () => {
    start(1);
    playback.toggle();
    wait(1000);
    expect(playback.turn()).toBe(1);
    expect(playback.isPlaying()).toBe(true);
    worker.send({ kind: 'frames', frames: [frame(2)] });
    wait(100);
    expect(playback.turn()).toBe(2);
  });

  it('pauses when the user moves', () => {
    start(3);
    playback.toggle();
    playback.step(1);
    expect(playback.isPlaying()).toBe(false);
  });

  it('starts at the beginning of a new match', () => {
    start(3);
    playback.seek(3);
    start(5);
    expect(playback.turn()).toBe(0);
    expect(playback.lastTurn()).toBe(5);
  });
});
