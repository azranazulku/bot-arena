import { TestBed } from '@angular/core/testing';
import { App } from './app';

describe('App', () => {
  it('shows the title', async () => {
    const fixture = TestBed.createComponent(App);
    await fixture.whenStable();
    const page: HTMLElement = fixture.nativeElement;
    expect(page.querySelector('h1')?.textContent).toBe('Bot Arena');
  });
});
