"use client";

import { useEffect, useState } from "react";
import { Lockup } from "./Brand";
import { WindowsGlyph } from "./Icons";
import { DOWNLOAD_URL } from "@/lib/links";

const LINKS = [
  { href: "#why", label: "Why Aethr" },
  { href: "#how", label: "How it works" },
  { href: "#features", label: "Features" },
  { href: "#privacy", label: "Privacy" },
  { href: "#faq", label: "FAQ" },
];

export default function Nav() {
  const [scrolled, setScrolled] = useState(false);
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
    document.body.style.overflow = open ? "hidden" : "";
    return () => {
      document.body.style.overflow = "";
    };
  }, [open]);

  return (
    <>
      <header className={`nav ${scrolled ? "is-scrolled" : ""}`}>
        <div className="nav-inner">
          <a href="#top" className="nav-brand" aria-label="Aethr Flow, home">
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
              href={DOWNLOAD_URL}
              target="_blank"
              rel="noreferrer"
            >
              <WindowsGlyph />
              Download for Windows
            </a>
            <button
              type="button"
              className={`nav-burger ${open ? "is-open" : ""}`}
              aria-label={open ? "Close menu" : "Open menu"}
              aria-expanded={open}
              onClick={() => setOpen((v) => !v)}
            >
              <span />
              <span />
            </button>
          </div>
        </div>

        <div className={`nav-sheet ${open ? "is-open" : ""}`} aria-hidden={!open}>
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
              href={DOWNLOAD_URL}
              target="_blank"
              rel="noreferrer"
              onClick={() => setOpen(false)}
              tabIndex={open ? 0 : -1}
            >
              <WindowsGlyph />
              Download for Windows
            </a>
            <p className="nav-sheet-note">Free during beta · Windows 10 &amp; 11</p>
          </nav>
        </div>
      </header>
    </>
  );
}
