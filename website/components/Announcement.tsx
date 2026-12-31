"use client";

import { useState, useSyncExternalStore } from "react";
import { VERSION } from "@/lib/links";

const STORAGE_KEY = "aethr-announce-dismissed-v1";

function subscribe(listener: () => void) {
  window.addEventListener("storage", listener);
  return () => window.removeEventListener("storage", listener);
}

function isDismissed() {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

export default function Announcement() {
  const [closed, setClosed] = useState(false);
  const dismissed = useSyncExternalStore(subscribe, isDismissed, () => false);
  const visible = !closed && !dismissed;

  const dismiss = () => {
    setClosed(true);
    try {
      window.localStorage.setItem(STORAGE_KEY, "1");
    } catch {
      /* ignore */
    }
  };

  return (
    <div
      className={`announce ${visible ? "" : "is-hidden"}`}
      role="region"
      aria-label="Beta announcement"
      aria-hidden={!visible}
    >
      <div className="announce-clip">
        <div className="announce-inner">
          <span className="announce-dot" aria-hidden="true" />
          <span className="announce-text">
            Aethr Flow {VERSION} is in beta. The whole app is free while it lasts.
          </span>
          <a href="#beta" tabIndex={visible ? 0 : -1}>What happens at 1.0</a>
        </div>
      </div>
      <button
        type="button"
        className="announce-close"
        aria-label="Dismiss announcement"
        tabIndex={visible ? 0 : -1}
        onClick={dismiss}
      >
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path
            d="M3.5 3.5l9 9m0-9l-9 9"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
          />
        </svg>
      </button>
    </div>
  );
}
