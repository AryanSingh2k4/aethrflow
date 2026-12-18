"use client";

import { useEffect, useState } from "react";
import { Lockup } from "./Brand";
import { WindowsGlyph } from "./Icons";
import { DOWNLOAD_URL, VERSION } from "@/lib/links";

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
    const onScroll = () => setScrolled(window.scrollY > 12);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);

  useEffect(() => {
    document.body.style.overflow = open ? "hidden" : "";
    return () => {
      document.body.style.overflow = "";
    };
  }, [open]);

  return (
    <>
      <div className="announce">
        <div className="announce-inner">
          <span className="announce-dot" aria-hidden="true" />
          <span>
            Aethr Flow {VERSION} is in beta — the whole app is free while it lasts.
          </span>
          <a href="#beta">What happens at 1.0</a>
        </div>
      </div>

      <header className={`nav ${scrolled ? "is-scrolled" : ""}`}>
        <div className="nav-inner">
          <a href="#top" className="nav-brand" aria-label="Aethr Flow — home">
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
            <a className="btn btn-ink btn-sm nav-cta" href={DOWNLOAD_URL} target="_blank" rel="noreferrer">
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

        <div className={`nav-sheet ${open ? "is-open" : ""}`}>
          <nav aria-label="Mobile">
            {LINKS.map((l) => (
              <a key={l.href} href={l.href} onClick={() => setOpen(false)}>
                {l.label}
              </a>
            ))}
            <a
              className="btn btn-ink nav-sheet-cta"
              href={DOWNLOAD_URL}
              target="_blank"
              rel="noreferrer"
              onClick={() => setOpen(false)}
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
