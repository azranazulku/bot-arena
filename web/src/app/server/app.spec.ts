import { ComponentFixture, TestBed } from '@angular/core/testing';
import { CREATE_WORKER } from '../engine/match-runner';
import { FakeWorker, frame } from '../engine/testing';
import { LadderBot, MatchInfo } from './api';
import { App } from './app';

const bot = (id: number, changes: Partial<LadderBot> = {}): LadderBot => ({
  id,
  name: `bot${id}`,
  owner: 'somebody',
  rating: 1200,
  games: 0,
  active: true,
  ...changes,
});

const match = (id: number, changes: Partial<MatchInfo> = {}): MatchInfo => ({
  id,
  seed: '18446744073709551615',
  status: 'finished',
  rated: true,
  createdAt: 1_700_000_000,
  outcome: 1,
  turns: 10,
  hasReplay: true,
  sides: [
    { bot: 1, name: '<i>one</i>', owner: 'a', ratingChange: 16 },
    { bot: 2, name: 'two', owner: null, ratingChange: -16 },
  ],
  ...changes,
});

describe('App with a server', () => {
  let fixture: ComponentFixture<App>;
  let page: HTMLElement;
  let worker: FakeWorker;
  let requests: { method: string; path: string; options: RequestInit }[];
  /** What the server answers, by method and path. Everything else is not found. */
  let answers: Record<string, unknown>;

  const text = (selector: string) =>
    page.querySelector(selector)?.textContent.replace(/\s+/g, ' ').trim();
  const button = (label: string) =>
    [...page.querySelectorAll('button')].find((button) => button.textContent.trim() === label);
  const eventually = (check: () => void) =>
    vi.waitFor(async () => {
      await fixture.whenStable();
      check();
    });

  const open = (hash: string) => {
    history.replaceState(null, '', `/${hash}`);
    const create = () => (worker = new FakeWorker()) as unknown as Worker;
    TestBed.configureTestingModule({ providers: [{ provide: CREATE_WORKER, useValue: create }] });
    fixture = TestBed.createComponent(App);
    page = fixture.nativeElement;
  };

  beforeEach(() => {
    requests = [];
    answers = { 'GET ladder': [bot(1, { name: '<b>x</b>' }), bot(2, { owner: null })] };
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        disconnect() {}
      },
    );
    vi.stubGlobal('fetch', async (address: string | URL, options: RequestInit = {}) => {
      if (!`${address}`.startsWith('/api/')) return new Response(new Uint8Array([1]));
      const path = `${address}`.slice('/api/'.length);
      const method = options.method ?? 'GET';
      requests.push({ method, path, options });
      const answer = answers[`${method} ${path}`];
      if (answer instanceof Response) return answer.clone();
      if (answer !== undefined) return Response.json(answer);
      const status = path === 'me' ? 401 : 404;
      return Response.json({ error: 'not found' }, { status });
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    history.replaceState(null, '', '/');
  });

  it('shows the ladder to everybody and names as plain text', async () => {
    open('#/ladder');
    await eventually(() => expect(page.querySelectorAll('tbody tr').length).toBe(2));
    expect(text('tbody tr td:nth-child(2)')).toBe('<b>x</b>');
    expect(page.querySelector('tbody b')).toBeNull();
    expect(text('tbody tr:nth-child(2) td:nth-child(3)')).toBe('built-in');
    expect(button('Challenge')).toBeUndefined();
    expect(text('.account a')).toBe('Log in with GitHub');
  });

  it('sends the token of the session with a challenge', async () => {
    answers['GET me'] = { login: 'me', csrfToken: 'secret' };
    answers['GET bots'] = [bot(5), bot(6, { active: false })];
    answers['POST matches'] = { id: 77 };
    answers['GET matches/77'] = match(77, { status: 'queued', outcome: null, hasReplay: false });
    open('#/ladder');
    await eventually(() => expect(button('Challenge')).toBeDefined());
    expect(page.querySelectorAll('option').length).toBe(1);
    button('Challenge')!.click();
    await vi.waitFor(() => expect(location.hash).toBe('#/matches/77'));
    const { options } = requests.find((request) => request.method === 'POST')!;
    expect(options.headers).toMatchObject({ 'X-CSRF-Token': 'secret' });
    expect(JSON.parse(options.body as string)).toEqual({ bot: 5, opponent: 1 });
  });

  it('lists matches with their results', async () => {
    answers['GET matches?'] = [match(9), match(8, { status: 'queued', outcome: null })];
    open('#/matches');
    await eventually(() => expect(page.querySelectorAll('tbody tr').length).toBe(2));
    expect(text('tbody tr td:nth-child(2)')).toBe('<i>one</i> +16');
    expect(text('tbody tr td:nth-child(3)')).toBe('two −16');
    expect(text('tbody tr td:nth-child(4)')).toBe('<i>one</i> wins');
    expect(text('tbody tr:nth-child(2) td:nth-child(4)')).toBe('Waiting');
    expect(page.querySelector('tbody i')).toBeNull();
  });

  it('plays the replay of a match', async () => {
    answers['GET matches/9'] = match(9);
    answers['GET matches/9/replay'] = new Response(new Uint8Array([4, 5]));
    open('#/matches/9');
    await eventually(() => expect(worker?.requests.length).toBe(1));
    expect(worker.requests[0]).toMatchObject({ kind: 'watch', file: new Uint8Array([4, 5]) });
    worker.send({ kind: 'started', walls: new Uint8Array(1024), frame: frame(0) });
    worker.send({ kind: 'frames', frames: [frame(1, {}, { health: 0 })] });
    worker.send({ kind: 'finished', outcome: 1, replay: new Uint8Array([4, 5]) });
    await eventually(() => expect(button('Last')!.disabled).toBe(false));
    button('Last')!.click();
    await eventually(() =>
      expect(text('app-match-summary h2')).toBe('<i>one</i> (A) wins after 1 turns'),
    );
    expect(text('.page-header p')).toContain('seed 18446744073709551615');
  });

  it('waits for a match that has not been played yet', async () => {
    vi.useFakeTimers();
    try {
      answers['GET matches/9'] = match(9, { status: 'queued', outcome: null, hasReplay: false });
      open('#/matches/9');
      await vi.advanceTimersByTimeAsync(100);
      expect(text('[role=status]')).toBe('Waiting…');
      answers['GET matches/9'] = match(9, { hasReplay: false });
      await vi.advanceTimersByTimeAsync(2000);
      expect(text('app-match-view > .notice')).toContain('has been deleted');
      const count = requests.length;
      await vi.advanceTimersByTimeAsync(10_000);
      expect(requests.length).toBe(count);
    } finally {
      vi.useRealTimers();
    }
  });

  it('uploads a bot after the engine has checked it', async () => {
    answers['GET me'] = { login: 'me', csrfToken: 'secret' };
    answers['GET bots'] = [];
    answers['POST bots?name=my+%26+bot'] = bot(1);
    open('#/bots');
    await eventually(() => expect(page.querySelector('input[type=file]')).not.toBeNull());
    const input = page.querySelector<HTMLInputElement>('input[type=file]')!;
    Object.defineProperty(input, 'files', { value: [new File(['x'], 'my & bot.elf')] });
    input.dispatchEvent(new Event('change'));
    await vi.waitFor(() => expect(worker?.requests[0]?.kind).toBe('check'));
    worker.send({ kind: 'checked' });
    await eventually(() => expect(button('Upload to the ladder')!.disabled).toBe(false));
    button('Upload to the ladder')!.click();
    await vi.waitFor(() =>
      expect(requests.some((request) => request.method === 'POST')).toBe(true),
    );
    const { path, options } = requests.find((request) => request.method === 'POST')!;
    expect(path).toBe('bots?name=my+%26+bot');
    expect(options.headers).toMatchObject({ 'X-CSRF-Token': 'secret' });
  });

  it('shows why the server rejects something', async () => {
    answers['GET me'] = { login: 'me', csrfToken: 'secret' };
    answers['GET bots'] = [bot(5)];
    answers['POST matches'] = Response.json({ error: 'too many requested' }, { status: 429 });
    open('#/ladder');
    await eventually(() => expect(button('Challenge')).toBeDefined());
    button('Challenge')!.click();
    await eventually(() =>
      expect(text('.error')).toBe('The match could not be requested: too many requested.'),
    );
  });

  it('logs out and tells about a failed login', async () => {
    answers['GET me'] = { login: '<b>me</b>', csrfToken: 'secret' };
    answers['POST auth/logout'] = new Response(null, { status: 204 });
    open('?login=failed#/ladder');
    await eventually(() => expect(text('.account bdi')).toBe('<b>me</b>'));
    expect(text('.error')).toContain('login did not work');
    expect(location.search).toBe('');
    button('Log out')!.click();
    await eventually(() => expect(text('.account a')).toBe('Log in with GitHub'));
  });
});
