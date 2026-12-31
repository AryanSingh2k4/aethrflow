"use client";

import { useEffect, useRef, useState } from "react";
import { Lockup } from "./Brand";
import { WindowsGlyph } from "./Icons";
import { SETUP_URL } from "@/lib/links";

const LINKS = [
  { href: "#why", label: "Why Aethr" },
  { href: "#how", label: "How it works" },
  { href: "#features", label: "Features" },
  { href: "#privacy", label: "Privacy" },
  { href: "#faq", label: "FAQ" },
];

export default function Nav() {
  const [scrolled, setScrolled] = useState(false);
  const toggle = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    let raf = 0;
    const update = () => {
      raf = 0;
      setScrolled(window.scrollY > 12);
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(update);
    };
    update();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      if (raf) cancelAnimationFrame(raf);
    };
  }, []);

  useEffect(() => {
    if (!open) return;
    const previous = document.body.style.overflow;
    const desktop = window.matchMedia("(min-width: 981px)");
    const close = () => setOpen(false);
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        close();
        toggle.current?.focus();
      }
    };
    document.body.style.overflow = "hidden";
    desktop.addEventListener("change", close);
    window.addEventListener("keydown", onKey);
    return () => {
      desktop.removeEventListener("change", close);
      window.removeEventListener("keydown", onKey);
      document.body.style.overflow = previous;
    };
  }, [open]);

  return (
    <>
      <header className={`nav ${scrolled ? "is-scrolled" : ""}`}>
        <div className="nav-inner">
          <a href="#top" className="nav-brand" onClick={() => setOpen(false)} aria-label="Aethr Flow, home">
            <Lockup className="nav-lockup" />
          </a>

          <nav className="nav-links" aria-label="Primary">
            {LINKS.map((l) => (
              <a key={l.href} href={l.href}>
                {l.label}
              </a>
            ))}
          </nav>

          <div className="nav-actions">
            <a
              className="btn btn-ink btn-sm nav-cta"
              href={SETUP_URL}
              target="_blank"
              rel="noreferrer"
            >
              <WindowsGlyph />
              Windows setup
            </a>
            <button
              type="button"
              className={`nav-burger ${open ? "is-open" : ""}`}
              aria-label={open ? "Close menu" : "Open menu"}
              ref={toggle}
              aria-controls="mobile-menu"
              aria-expanded={open}
              onClick={() => setOpen((v) => !v)}
            >
              <span />
              <span />
            </button>
          </div>
        </div>

        <div id="mobile-menu" className={`nav-sheet ${open ? "is-open" : ""}`} aria-hidden={!open}>
          <nav aria-label="Mobile">
            {LINKS.map((l, i) => (
              <a
                key={l.href}
                href={l.href}
                style={{ transitionDelay: `${60 + i * 35}ms` }}
                onClick={() => setOpen(false)}
                tabIndex={open ? 0 : -1}
              >
                {l.label}
              </a>
            ))}
            <a
              className="btn btn-ink nav-sheet-cta"
              href={SETUP_URL}
              target="_blank"
              rel="noreferrer"
              onClick={() => setOpen(false)}
              tabIndex={open ? 0 : -1}
            >
              <WindowsGlyph />
              Windows setup
            </a>
            <p className="nav-sheet-note">Free during beta · Windows 10 &amp; 11</p>
          </nav>
        </div>
      </header>
    </>
  );
}
