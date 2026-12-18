"use client";

import { useEffect, useRef, useState, type CSSProperties } from "react";

type Props = {
  /** One string per line. Wrap italic words in *asterisks*. */
  lines: string[];
  as?: "h1" | "h2" | "h3" | "p";
  className?: string;
  /** Start the animation on mount instead of when scrolled into view. */
  immediate?: boolean;
  /** Extra delay in ms before the first word moves. */
  baseDelay?: number;
  id?: string;
};

type Word = { text: string; em: boolean };

function wordsOf(line: string): Word[] {
  const words: Word[] = [];
  line.split("*").forEach((segment, i) => {
    const em = i % 2 === 1;
    segment.split(/\s+/).forEach((part) => {
      if (part) words.push({ text: part, em });
    });
  });
  return words;
}

export default function SplitHeading({
  lines,
  as: Tag = "h2",
  className = "",
  immediate = false,
  baseDelay = 0,
  id,
}: Props) {
  const ref = useRef<HTMLElement | null>(null);
  const [shown, setShown] = useState(false);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    if (immediate || reduce || typeof IntersectionObserver === "undefined") {
      const t = window.setTimeout(() => setShown(true), immediate && !reduce ? 60 : 0);
      return () => window.clearTimeout(t);
    }
    const io = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            setShown(true);
            io.disconnect();
          }
        }
      },
      { threshold: 0.25, rootMargin: "0px 0px -8% 0px" }
    );
    io.observe(el);
    return () => io.disconnect();
  }, [immediate]);

  let wordIndex = 0;
  const plain = lines.map((l) => l.replace(/\*/g, "")).join(" ");
  const parsed = lines.map(wordsOf);

  return (
    <Tag
      // @ts-expect-error polymorphic ref
      ref={ref}
      id={id}
      className={`sh ${shown ? "is-in" : ""} ${className}`.trim()}
      aria-label={plain}
      style={{ "--base": `${baseDelay}ms` } as CSSProperties}
    >
      {parsed.map((words, li) => (
        <span className="sh-line" key={li} aria-hidden="true">
          {words.map((w, wi) => {
            const idx = wordIndex++;
            return (
              <span className="sh-w" key={wi} style={{ "--i": idx } as CSSProperties}>
                <span className={`sh-inner ${w.em ? "sh-em" : ""}`}>{w.text}</span>
              </span>
            );
          })}
        </span>
      ))}
    </Tag>
  );
}
