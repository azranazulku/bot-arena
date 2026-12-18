import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Playground } from './playground';
import { CREATE_WORKER } from './engine/match-runner';
import { FakeWorker, frame } from './engine/testing';

describe('Playground', () => {
  let worker: FakeWorker;
  let fixture: ComponentFixture<Playground>;
  let page: HTMLElement;

  const text = (selector: string) =>
    page.querySelector(selector)?.textContent.replace(/\s+/g, ' ').trim();
  const click = (label: string) =>
    [...page.querySelectorAll('button')]
      .find((button) => button.textContent.trim() === label)!
      .click();
  const upload = async (file: File) => {
    const input = page.querySelector<HTMLInputElement>('input[type=file]')!;
    Object.defineProperty(input, 'files', { value: [file], configurable: true });
    input.dispatchEvent(new Event('change'));
    await vi.waitFor(() => expect(worker.requests[0].kind).toBe('check'));
  };

  beforeEach(async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        disconnect() {}
      },
    );
    vi.stubGlobal('fetch', async () => new Response(new Uint8Array([1])));
    const create = () => (worker = new FakeWorker()) as unknown as Worker;
    TestBed.configureTestingModule({ providers: [{ provide: CREATE_WORKER, useValue: create }] });
    fixture = TestBed.createComponent(Playground);
    page = fixture.nativeElement;
    await vi.waitFor(() => expect(worker).toBeDefined());
    await fixture.whenStable();
  });

  afterEach(() => vi.unstubAllGlobals());

  const play = async (log: string) => {
    worker.send({ kind: 'started', walls: new Uint8Array(1024), frame: frame(0) });
    worker.send({ kind: 'frames', frames: [frame(1, { log }, { health: 0 })] });
    worker.send({ kind: 'finished', outcome: 1, replay: new Uint8Array([1]) });
    click('Last');
    await fixture.whenStable();
    // The button is only enabled after the turns have been shown.
    click('Last');
    await fixture.whenStable();
  };

  it('starts a match right away and shows its result at the end', async () => {
    expect(worker.requests).toMatchObject([{ kind: 'play', seed: 2n }]);
    await play('');
    expect(text('app-match-summary h2')).toBe('hunter (A) wins after 1 turns');
  });

  it('shows log output as plain text', async () => {
    await play('<img src=x><b>bold</b>');
    expect(text('.log bdi')).toBe('<img src=x><b>bold</b>');
    expect(page.querySelector('.log img, .log b')).toBeNull();
  });

  it('shows the name of an uploaded file as plain text', async () => {
    await upload(new File(['x'], '<b>bot</b>.elf'));
    worker.send({ kind: 'checked' });
    await vi.waitFor(async () => {
      await fixture.whenStable();
      expect(
        page.querySelector<HTMLSelectElement>('app-bot-picker select')!.selectedOptions[0]
          .textContent,
      ).toBe('<b>bot</b>');
    });
    click('Run match');
    await vi.waitFor(async () => {
      await fixture.whenStable();
      expect(text('app-bot-panel h2 .name')).toBe('<b>bot</b>');
    });
    expect(page.querySelector('h2 b')).toBeNull();
  });

  it('explains why a file is rejected and keeps the chosen bot', async () => {
    await upload(new File(['x'], 'notes.txt'));
    worker.send({ kind: 'failed', reason: 'not an ELF file' });
    await vi.waitFor(async () => {
      await fixture.whenStable();
      expect(text('app-bot-picker .error')).toBe('This file cannot be used: not an ELF file.');
    });
    expect(
      page.querySelector<HTMLSelectElement>('app-bot-picker select')!.selectedOptions[0]
        .textContent,
    ).toBe('hunter');
  });
});
