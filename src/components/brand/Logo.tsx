import * as React from "react";

import markSvg from "@/assets/brand/aethr-flow-mark.svg?raw";
import lockupSvg from "@/assets/brand/aethr-flow-lockup.svg?raw";

/**
 * The mark is one hand-drawn stroke: it starts as a scribble, loops once, and
 * settles into a straight line — the same line the wordmark sits on.
 *
 * Both assets are inlined (not `<img>`) so they inherit `currentColor` and flip
 * with the theme. The letters are outlined, so the lockup needs no font.
 *
 * The aspect ratio is read from the SVG's own `viewBox`, so a new export does
 * not require a code change here.
 */
function aspect(svg: string, fallback: number): number {
  const match = /viewBox="([-\d.]+) ([-\d.]+) ([\d.]+) ([\d.]+)"/.exec(svg);
  if (!match) return fallback;
  const width = Number(match[3]);
  const height = Number(match[4]);
  return width > 0 && height > 0 ? width / height : fallback;
}

const MARK_RATIO = aspect(markSvg, 1.42);
const LOCKUP_RATIO = aspect(lockupSvg, 5.36);

function sized(svg: string): string {
  return svg.replace(
    "<svg ",
    '<svg width="100%" height="100%" preserveAspectRatio="xMidYMid meet" '
  );
}

export function Logo({ size = 22 }: { size?: number }) {
  return (
    <span
      role="img"
      aria-label="Aethr Flow"
      style={{
        display: "inline-flex",
        width: size * MARK_RATIO,
        height: size,
        color: "inherit",
        flexShrink: 0,
      }}
      dangerouslySetInnerHTML={{ __html: sized(markSvg) }}
    />
  );
}

export function Wordmark({
  height = 24,
  color,
}: {
  height?: number;
  color?: string;
}) {
  return (
    <span
      role="img"
      aria-label="Aethr Flow"
      style={{
        display: "inline-flex",
        width: height * LOCKUP_RATIO,
        height,
        color: color ?? "var(--text-strong)",
        flexShrink: 0,
      }}
      dangerouslySetInnerHTML={{ __html: sized(lockupSvg) }}
    />
  );
}
