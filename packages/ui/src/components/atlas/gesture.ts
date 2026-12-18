import type { Frame } from './view';

type Contact = { x: number; y: number };
const distance = (p: Contact, q: Contact) => Math.hypot(p.x - q.x, p.y - q.y);

// Track pointer IDs so lifting either finger after pinching cannot select a play.
export function gestures(
  view: () => Frame,
  move: (dx: number, dy: number, factor: number, anchor: Contact) => void,
  pick: (p: Contact, radius: number) => void,
  hover: (p?: Contact) => void,
) {
  const contacts = new Map<number, Contact>();
  let origin: Contact | undefined;
  const point = (event: PointerEvent) => ({ x: event.offsetX, y: event.offsetY });
  function down(event: PointerEvent) {
    if (event.button !== 0) return;
    const canvas = event.currentTarget as HTMLCanvasElement;
    canvas.focus({ preventScroll: true });
    canvas.setPointerCapture(event.pointerId);
    contacts.set(event.pointerId, point(event));
    origin = contacts.size === 1 ? point(event) : undefined;
    hover();
  }
  function drag(event: PointerEvent) {
    const before = contacts.get(event.pointerId);
    const now = point(event);
    if (!before) {
      if (!contacts.size && event.pointerType === 'mouse') hover(now);
      return;
    }
    if (origin && distance(origin, now) < 4) return;
    origin = undefined;
    contacts.set(event.pointerId, now);
    if (contacts.size === 1) move(now.x - before.x, now.y - before.y, 1, before);
    else if (contacts.size === 2) {
      const other = Array.from(contacts.values()).find((p) => p !== now)!;
      const factor = distance(now, other) / Math.max(1, distance(before, other));
      move((now.x - before.x) / 2, (now.y - before.y) / 2, factor, {
        x: (before.x + other.x) / 2,
        y: (before.y + other.y) / 2,
      });
    }
  }
  function up(event: PointerEvent) {
    if (!contacts.delete(event.pointerId)) return;
    if (origin && event.type === 'pointerup' && distance(origin, point(event)) < 4)
      pick(point(event), event.pointerType === 'touch' ? 20 : 11);
    origin = undefined;
  }
  function wheel(event: WheelEvent) {
    event.preventDefault();
    const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? view().h : 1;
    hover();
    move(0, 0, Math.exp(-Math.max(-1, Math.min(1, event.deltaY * unit * 0.002))), {
      x: event.offsetX,
      y: event.offsetY,
    });
  }
  return { down, drag, up, wheel };
}
