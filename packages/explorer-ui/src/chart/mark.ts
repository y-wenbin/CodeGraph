import type { Group } from "../model";

/** One silhouette per family, so the map still reads without colour. */
export function mark(path: Path2D, group: Group, x: number, y: number, r: number): void {
  switch (group) {
    case "code":
      path.moveTo(x + r, y);
      path.arc(x, y, r, 0, Math.PI * 2);
      return;
    case "interface":
      path.roundRect(x - r * 0.95, y - r * 0.95, r * 1.9, r * 1.9, r * 0.45);
      return;
    case "data":
      path.rect(x - r * 1.15, y - r * 0.8, r * 2.3, r * 1.6);
      return;
    case "contract":
      path.moveTo(x, y - r * 1.25);
      path.lineTo(x + r * 1.25, y);
      path.lineTo(x, y + r * 1.25);
      path.lineTo(x - r * 1.25, y);
      path.closePath();
      return;
    case "product":
      for (let i = 0; i < 6; i++) {
        const a = (i * Math.PI) / 3;
        const px = x + Math.cos(a) * r * 1.15;
        const py = y + Math.sin(a) * r * 1.15;
        if (i === 0) path.moveTo(px, py);
        else path.lineTo(px, py);
      }
      path.closePath();
      return;
    case "test":
      path.moveTo(x, y - r * 1.15);
      path.lineTo(x + r * 1.1, y + r * 0.8);
      path.lineTo(x - r * 1.1, y + r * 0.8);
      path.closePath();
  }
}
