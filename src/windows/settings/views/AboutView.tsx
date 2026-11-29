import * as React from "react";

import { Button, Sticker } from "@/components/ui";
import { Wordmark } from "@/components/brand/Logo";
import { bridge } from "@/lib/api";

const STACK = ["Tauri 2", "Rust", "React", "Whisper"];

const CREDITS: { name: string; licence: string; url: string }[] = [
  {
    name: "NVIDIA Parakeet TDT 0.6B v2",
    licence: "CC-BY-4.0",
    url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2",
  },
  {
    name: "Silero VAD",
    licence: "MIT",
    url: "https://github.com/snakers4/silero-vad",
  },
  {
    name: "Qwen3-0.6B",
    licence: "Apache-2.0",
    url: "https://huggingface.co/Qwen/Qwen3-0.6B",
  },
  {
    name: "sherpa-onnx",
    licence: "Apache-2.0",
    url: "https://github.com/k2-fsa/sherpa-onnx",
  },
  {
    name: "Tauri",
    licence: "MIT / Apache-2.0",
    url: "https://tauri.app",
  },
];

export function AboutView() {
  return (
    <div style={{ paddingTop: 8 }}>
      {/* ---- masthead ---- */}
      <div
        className="col"
        style={{ alignItems: "center", textAlign: "center" }}
      >
        <Wordmark />
        <div
          className="row"
          style={{ alignItems: "center", gap: 14, marginTop: 16 }}
        >
          <span className="mono" style={{ color: "var(--text-secondary)" }}>
            0.1.0
          </span>
          <Sticker tone="neutral">Beta</Sticker>
        </div>
        <p
          style={{
            marginTop: 22,
            maxWidth: 430,
            fontSize: 17,
            lineHeight: 1.55,
            color: "var(--text-secondary)",
          }}
        >
          Offline dictation for Windows. Built by one person who got tired of
          typing.
        </p>
        <p
          style={{
            marginTop: 16,
            fontSize: 15,
            color: "var(--text-secondary)",
          }}
        >
          {STACK.join(" · ")}
        </p>
      </div>

      <hr className="hairline" style={{ margin: "32px 0 28px" }} />

      {/* ---- credits ---- */}
      <h2 className="h2">Open source we stand on</h2>
      <div className="list" style={{ marginTop: 8 }}>
        {CREDITS.map((credit) => (
          <button
            key={credit.name}
            type="button"
            className="list-row"
            onClick={() => void bridge.openUrl(credit.url)}
            style={{
              width: "100%",
              gap: 16,
              textAlign: "left",
              cursor: "pointer",
            }}
          >
            <span
              className="grow"
              style={{ fontSize: 15, color: "var(--ink)" }}
            >
              {credit.name}
            </span>
            <span className="mono" style={{ color: "var(--text-secondary)" }}>
              {credit.licence}
            </span>
          </button>
        ))}
      </div>

      <p
        style={{
          marginTop: 12,
          fontSize: 14,
          lineHeight: 1.55,
          color: "var(--text-secondary)",
        }}
      >
        Parakeet TDT 0.6B v2 is CC-BY-4.0. Attribution is required, and this
        page is where it lives.
      </p>

      {/* ---- teams ---- */}
      <div
        style={{
          marginTop: 40,
          padding: "22px 24px",
          border: "1px solid var(--line)",
          borderRadius: "var(--r-lg)",
        }}
      >
        <div
          className="row between"
          style={{ alignItems: "center", gap: 24 }}
        >
          <div className="col" style={{ gap: 6, minWidth: 0 }}>
            <span className="h3">For teams</span>
            <span
              style={{
                fontSize: 15,
                lineHeight: 1.5,
                color: "var(--text-secondary)",
              }}
            >
              Offline installer and a signed volume licence.
            </span>
            <span
              style={{
                fontSize: 15,
                lineHeight: 1.5,
                color: "var(--text-secondary)",
              }}
            >
              No data processor, because there is no data.
            </span>
          </div>
          <Button
            variant="ghost"
            onClick={() =>
              void bridge.openUrl(
                "mailto:hello@aethrflow.com?subject=Aethr%20Flow%20for%20teams"
              )
            }
            style={{ flexShrink: 0 }}
          >
            Talk to us
          </Button>
        </div>
      </div>

      {/* ---- small print ---- */}
      <div
        className="col"
        style={{
          alignItems: "center",
          textAlign: "center",
          gap: 4,
          marginTop: 36,
          paddingBottom: 8,
        }}
      >
        <p
          style={{
            maxWidth: 400,
            fontSize: 14,
            lineHeight: 1.55,
            color: "var(--text-secondary)",
          }}
        >
          Aethr Flow is an independent product. Not affiliated with Wispr Flow
          or Microsoft.
        </p>
        <p style={{ fontSize: 14, color: "var(--text-tertiary)" }}>
          © 2026 Aethr Flow
        </p>
      </div>
    </div>
  );
}
