import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  afterRenderEffect,
  computed,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { Frame } from '../engine/protocol';
import { drawArena } from './draw';

/** Shows one frame of a match on a canvas. */
@Component({
  selector: 'app-arena',
  template: `<canvas #canvas class="arena" role="img" [attr.aria-label]="description()"></canvas>`,
})
export class Arena {
  readonly walls = input.required<Uint8Array | null>();
  readonly frame = input.required<Frame | null>();
  readonly showVision = input(true);

  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');
  /** Side length in device pixels, so the drawing is sharp on every display. */
  private readonly size = signal(0);

  protected readonly description = computed(() => {
    const frame = this.frame();
    if (!frame) return 'Arena, no match yet';
    const [a, b] = frame.players.map(
      (tank) => `at column ${tank.x + 1}, row ${tank.y + 1}, health ${tank.health}`,
    );
    return `Arena after turn ${frame.turn}. Tank A ${a}. Tank B ${b}.`;
  });

  constructor() {
    const destroyRef = inject(DestroyRef);
    afterNextRender(() => {
      const element = this.canvas().nativeElement;
      const observer = new ResizeObserver(() =>
        this.size.set(Math.round(element.clientWidth * devicePixelRatio)),
      );
      observer.observe(element);
      destroyRef.onDestroy(() => observer.disconnect());
    });

    afterRenderEffect(() => {
      const size = this.size();
      const walls = this.walls();
      const frame = this.frame();
      const showVision = this.showVision();
      const element = this.canvas().nativeElement;
      if (size === 0) return;
      const context = element.getContext('2d');
      if (!context) return;
      // Setting the size also clears the canvas, so only do it when it changes.
      if (element.width !== size) element.width = element.height = size;
      if (walls && frame) drawArena(context, size, { walls, frame, showVision });
      else context.clearRect(0, 0, size, size);
    });
  }
}
