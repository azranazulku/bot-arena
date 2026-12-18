import { Component } from '@angular/core';
import { Playground } from './playground';

/**
 * The whole app on GitHub Pages: only the playground, which needs no server. The build for
 * the server replaces this file with server/app.ts; see angular.json.
 */
@Component({
  selector: 'app-root',
  imports: [Playground],
  template: `<app-playground />`,
})
export class App {}
