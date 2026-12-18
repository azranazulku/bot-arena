import { Component, computed, inject, input, model, signal } from '@angular/core';
import { MatchRunner } from '../engine/match-runner';
import { Bot } from './bot';
import { readBotFile } from './bot-file';
import { BUILT_IN_BOTS } from './built-in';

/** Chooses a built-in bot or an ELF file from the user's computer. */
@Component({
  selector: 'app-bot-picker',
  template: `
    <div class="row">
      <label class="field">
        <span><span class="badge" [class]="'player-' + letter()"></span>Bot {{ letter() }}</span>
        <select (change)="choose($event)">
          @for (option of options(); track option) {
            <option [value]="$index" [selected]="option === bot()">{{ option.name }}</option>
          }
        </select>
      </label>
      <label class="button upload">
        Upload .elf
        <input
          type="file"
          accept=".elf"
          [attr.aria-label]="'Upload an ELF file as bot ' + letter()"
          (change)="upload($event)"
        />
      </label>
    </div>
    @if (error()) {
      <p class="error" role="alert">This file cannot be used: {{ error() }}.</p>
    }
  `,
})
export class BotPicker {
  private readonly runner = inject(MatchRunner);
  private latestUpload = 0;

  readonly letter = input.required<string>();
  readonly bot = model.required<Bot>();

  private readonly uploaded = signal<Bot | null>(null);
  protected readonly error = signal('');
  protected readonly options = computed(() => {
    const uploaded = this.uploaded();
    return uploaded ? [...BUILT_IN_BOTS, uploaded] : BUILT_IN_BOTS;
  });

  protected choose(event: Event): void {
    this.latestUpload++;
    this.error.set('');
    this.bot.set(this.options()[Number((event.target as HTMLSelectElement).value)]);
  }

  protected async upload(event: Event): Promise<void> {
    const element = event.target as HTMLInputElement;
    const file = element.files?.[0];
    if (!file) return;
    const upload = ++this.latestUpload;
    this.error.set('');
    try {
      const bot = await readBotFile(file, (program) => this.runner.check(program));
      // Another choice may have been made while the file was checked.
      if (upload !== this.latestUpload) return;
      this.uploaded.set(bot);
      this.bot.set(bot);
    } catch (error) {
      if (upload === this.latestUpload) this.error.set((error as Error).message);
    } finally {
      // Allows choosing the same file again after it was rebuilt.
      element.value = '';
    }
  }
}
