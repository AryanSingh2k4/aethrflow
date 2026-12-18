"use client";

import { useEffect, useRef, useState } from "react";

export default function CurvedTicker({
  text,
  id,
  speed = 70,
  className = "",
}: {
  text: string;
  id: string;
  speed?: number;
  className?: string;
}) {
  const [copies, setCopies] = useState(3);
  const measureRef = useRef<SVGTextElement | null>(null);
  const pathRef = useRef<SVGPathElement | null>(null);
  const textPathRef = useRef<SVGTextPathElement | null>(null);
  const pathId = `curved-ticker-${id}`;

  useEffect(() => {
    const measure = measureRef.current;
    const path = pathRef.current;
    if (!measure || !path) return;
    const phraseLength = measure.getComputedTextLength();
    const pathLength = path.getTotalLength();
    if (!phraseLength || !pathLength) return;
    setCopies(Math.ceil(pathLength / phraseLength) + 2);
  }, [text]);

  useEffect(() => {
    const textPath = textPathRef.current;
    const measure = measureRef.current;
    if (!textPath || !measure) return;
    const phraseLength = measure.getComputedTextLength();
    if (!phraseLength) return;
    if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;

    let raf = 0;
    let startedAt: number | null = null;
    const tick = (now: number) => {
      if (startedAt === null) startedAt = now;
      const offset = (((now - startedAt) / 1000) * speed) % phraseLength;
      textPath.setAttribute("startOffset", String(offset));
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [copies, speed, text]);

  return (
    <svg className={`curved-ticker ${className}`.trim()} viewBox="0 0 1000 190" aria-hidden="true">
      <defs>
        <path ref={pathRef} id={pathId} d="M -80 36 Q 500 220 1080 36" />
      </defs>
      <text ref={measureRef} className="curved-ticker-measure" x="-9999" y="-9999">
        {text}
      </text>
      <text className="curved-ticker-text">
        <textPath ref={textPathRef} href={`#${pathId}`} startOffset="0">
          {text.repeat(copies)}
        </textPath>
      </text>
    </svg>
  );
}
