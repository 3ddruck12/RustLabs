import { afterNextRender, Component, ElementRef, signal, viewChild } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';

@Component({
  selector: 'app-root',
  imports: [],
  templateUrl: './app.html',
  styleUrl: './app.css',
})
export class App {
  private readonly preview = viewChild.required<ElementRef<HTMLElement>>('preview');
  protected readonly status = signal('Starting preview…');

  constructor() {
    afterNextRender(() => {
      const element = this.preview().nativeElement;
      const send = () => {
        const rect = element.getBoundingClientRect();
        invoke('set_preview_bounds', {
          x: rect.x,
          y: rect.y,
          width: rect.width,
          height: rect.height,
        })
          .then(() => this.status.set('Preview live'))
          .catch((error: unknown) => this.status.set(error instanceof Error ? error.message : String(error)));
      };
      send();
      const observer = new ResizeObserver(send);
      observer.observe(element);
      window.addEventListener('resize', send);
    });
  }
}
