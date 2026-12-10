"use client";

import { useCallback, useEffect, useRef } from "react";
import type { ReactNode } from "react";

/**
 * A map you pan instead of a page you scroll. The ground curves like a dome:
 * rows squeeze toward the top and bottom, columns lean in with them. Tiles are
 * ordinary DOM, placed with a projective transform, so they stay readable and
 * clickable.
 */

export interface Tile {
  id: string;
  /** [x, y, width, height] in world units, measured from the middle of the screen. */
  d?: [number, number, number, number];
  m?: [number, number, number, number];
  node: ReactNode;
  /** A repeat that only fills the world; hidden from assistive tech. */
  copy?: boolean;
}

const NARROW = 900;
const CELL = 112;

function project(x: number, y: number, w: number, h: number, k: number): [number, number] {
  const v = Math.max(-1.6, Math.min(1.6, y / (h / 2)));
  const sy = (h / 2) * (v - 0.11 * v * v * v);
  const sx = x * Math.max(0.55, 1 - k * v * v);
  return [sx + w / 2, sy + h / 2];
}

/** CSS matrix3d that maps a w x h box onto four screen points (clockwise from top left). */
function quadMatrix(w: number, h: number, p: [number, number][]) {
  const [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = p;
  const dx1 = x1 - x2, dx2 = x3 - x2, dx3 = x0 - x1 + x2 - x3;
  const dy1 = y1 - y2, dy2 = y3 - y2, dy3 = y0 - y1 + y2 - y3;
  const den = dx1 * dy2 - dx2 * dy1 || 1;
  const g = (dx3 * dy2 - dx2 * dy3) / den;
  const q = (dx1 * dy3 - dx3 * dy1) / den;
  const a = x1 - x0 + g * x1, b = x3 - x0 + q * x3;
  const d = y1 - y0 + g * y1, e = y3 - y0 + q * y3;
  return `matrix3d(${a / w},${d / w},0,${g / w},${b / h},${e / h},0,${q / h},0,0,1,0,${x0},${y0},0,1)`;
}

const wrap = (n: number, period: number) => ((((n + period / 2) % period) + period) % period) - period / 2;

export function Atlas({ tiles, inert }: { tiles: Tile[]; inert: boolean }) {
  const stage = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const nodes = useRef(new Map<string, HTMLDivElement>());
  const readX = useRef<HTMLSpanElement>(null);
  const readY = useRef<HTMLSpanElement>(null);
  const target = useRef({ x: 0, y: 0 });
  const pos = useRef({ x: 0, y: 0 });
  const frame = useRef(0);
  const size = useRef({ w: 0, h: 0 });
  const drag = useRef<{ x: number; y: number; moved: number } | null>(null);
  const reduce = useRef(false);

  const draw = useCallback(() => {
    const { w: realW, h: realH } = size.current;
    const el = canvas.current;
    if (!el || !realW) return;
    const narrow = realW < NARROW;
    // Very wide screens zoom the world instead of showing past its edge.
    const z = narrow ? 1 : Math.max(1, realW / 1600);
    const w = realW / z, h = realH / z;
    const k = narrow ? 0.07 : 0.17;
    const pw = narrow ? 1098 : 2600;
    const ph = narrow ? 1430 : 1150;
    const { x: ox, y: oy } = pos.current;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (el.width !== Math.round(realW * dpr) || el.height !== Math.round(realH * dpr)) {
      el.width = Math.round(realW * dpr);
      el.height = Math.round(realH * dpr);
    }
    const c = el.getContext("2d");
    if (c) {
      c.setTransform(dpr * z, 0, 0, dpr * z, 0, 0);
      c.clearRect(0, 0, w, h);
      c.strokeStyle = "rgba(238,240,245,0.13)";
      c.lineWidth = 1;
      c.beginPath();
      const reach = w;
      for (let gx = -reach - (ox % CELL); gx <= reach; gx += CELL) {
        for (let i = 0; i <= 24; i++) {
          const [px, py] = project(gx, -h * 0.75 + (i / 24) * h * 1.5, w, h, k);
          if (i === 0) c.moveTo(px, py);
          else c.lineTo(px, py);
        }
      }
      for (let gy = -h - (oy % CELL); gy <= h; gy += CELL) {
        const [, py] = project(0, gy, w, h, k);
        c.moveTo(0, py);
        c.lineTo(w, py);
      }
      c.stroke();
    }

    for (const t of tiles) {
      const node = nodes.current.get(t.id);
      if (!node) continue;
      const rect = narrow ? t.m : t.d;
      if (!rect) {
        node.style.visibility = "hidden";
        continue;
      }
      const [tx, ty, tw, th] = rect;
      const cx = wrap(tx + tw / 2 - ox, pw);
      const cy = wrap(ty + th / 2 - oy, ph);
      const x = cx - tw / 2, y = cy - th / 2;
      const quad: [number, number][] = [
        project(x, y, w, h, k),
        project(x + tw, y, w, h, k),
        project(x + tw, y + th, w, h, k),
        project(x, y + th, w, h, k),
      ];
      for (const point of quad) {
        point[0] *= z;
        point[1] *= z;
      }
      const off = quad.every(([px]) => px < -20) || quad.every(([px]) => px > realW + 20) ||
        quad.every(([, py]) => py < -20) || quad.every(([, py]) => py > realH + 20);
      node.style.visibility = off ? "hidden" : "visible";
      if (off) continue;
      const dims = `${tw}x${th}`;
      if (node.dataset.dims !== dims) {
        node.dataset.dims = dims;
        node.style.width = `${tw}px`;
        node.style.height = `${th}px`;
      }
      node.style.transform = quadMatrix(tw, th, quad);
    }

    if (readX.current) readX.current.textContent = `x ${ox.toFixed(2)}`;
    if (readY.current) readY.current.textContent = `y ${oy.toFixed(2)}`;
  }, [tiles]);

  const tick = useCallback(() => {
    const dx = target.current.x - pos.current.x;
    const dy = target.current.y - pos.current.y;
    const ease = reduce.current ? 1 : 0.085;
    pos.current.x += dx * ease;
    pos.current.y += dy * ease;
    const settled = Math.abs(dx) < 0.1 && Math.abs(dy) < 0.1;
    if (settled) pos.current = { ...target.current };
    draw();
    stage.current?.toggleAttribute("data-moving", !settled);
    frame.current = settled ? 0 : requestAnimationFrame(tick);
  }, [draw]);

  const move = useCallback(
    (dx: number, dy: number) => {
      target.current.x += dx;
      target.current.y += dy;
      if (!frame.current) frame.current = requestAnimationFrame(tick);
    },
    [tick],
  );

  useEffect(() => {
    const el = stage.current;
    if (!el) return;
    reduce.current = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    el.dataset.ready = "";
    const measure = () => {
      size.current = { w: el.clientWidth, h: el.clientHeight };
      draw();
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      move(e.deltaX * 0.9, e.deltaY * 0.9);
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => {
      ro.disconnect();
      el.removeEventListener("wheel", wheel);
      cancelAnimationFrame(frame.current);
      frame.current = 0;
    };
  }, [draw, move]);

  /** Bring a tile that receives keyboard focus into the middle. */
  const reveal = (t: Tile) => {
    const narrow = size.current.w < NARROW;
    const rect = narrow ? t.m : t.d;
    if (!rect) return;
    const [tx, ty, tw, th] = rect;
    const dx = tx + tw / 2 - target.current.x;
    const dy = ty + th / 2 - target.current.y;
    if (Math.abs(dx) > size.current.w / 2 - tw / 2 || Math.abs(dy) > size.current.h / 2 - th / 2) move(dx, dy);
  };

  return (
    <div
      ref={stage}
      inert={inert}
      role="region"
      aria-label="SolRoute map. Drag, scroll or use the arrow keys to look around."
      tabIndex={0}
      className="atlas relative h-full w-full touch-none overflow-hidden outline-none"
      onKeyDown={(e) => {
        const step = { ArrowLeft: [-220, 0], ArrowRight: [220, 0], ArrowUp: [0, -180], ArrowDown: [0, 180] }[e.key];
        if (step && e.target === e.currentTarget) {
          e.preventDefault();
          move(step[0], step[1]);
        }
        if (e.key === "Home") {
          e.preventDefault();
          move(-target.current.x, -target.current.y);
        }
      }}
      onPointerDown={(e) => {
        if (e.button === 0) drag.current = { x: e.clientX, y: e.clientY, moved: 0 };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d) return;
        const dx = e.clientX - d.x, dy = e.clientY - d.y;
        d.moved += Math.abs(dx) + Math.abs(dy);
        d.x = e.clientX;
        d.y = e.clientY;
        if (d.moved > 6) {
          e.currentTarget.setPointerCapture(e.pointerId);
          move(-dx * 1.4, -dy * 1.4);
        }
      }}
      onPointerUp={() => {
        // Left for onClickCapture, which runs after this.
        window.setTimeout(() => (drag.current = null), 0);
      }}
      onPointerCancel={() => (drag.current = null)}
      onClickCapture={(e) => {
        if (drag.current && drag.current.moved > 6) {
          e.preventDefault();
          e.stopPropagation();
        }
      }}
    >
      <canvas ref={canvas} aria-hidden="true" className="absolute inset-0 h-full w-full" />

      {tiles.map((t) => (
        <div
          key={t.id}
          ref={(el) => {
            if (el) nodes.current.set(t.id, el);
            else nodes.current.delete(t.id);
          }}
          aria-hidden={t.copy || undefined}
          onFocus={(e) => {
            if (e.target.matches(":focus-visible")) reveal(t);
          }}
          className="atlas-tile"
          data-copy={t.copy || undefined}
          data-tile={t.id}
          style={{ animationDelay: `${(tiles.indexOf(t) % 8) * 60}ms` }}
        >
          {t.node}
        </div>
      ))}

      <div aria-hidden="true" className="atlas-fade pointer-events-none absolute inset-0" />

      <p aria-hidden="true" className="pointer-events-none absolute left-4 top-3 hidden rounded-md bg-[var(--ink-page)] px-2 py-1 font-mono text-[12px] tabular-nums text-[var(--ink-text-2)] md:block">
        <span ref={readX}>x 0.00</span>
      </p>
      <p aria-hidden="true" className="pointer-events-none absolute right-4 top-3 hidden rounded-md bg-[var(--ink-page)] px-2 py-1 font-mono text-[12px] tabular-nums text-[var(--ink-text-2)] md:block">
        <span ref={readY}>y 0.00</span>
      </p>
    </div>
  );
}
