import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import "./globals.css";

const garamond = localFont({
  src: [
    { path: "./fonts/eb-garamond-latin-400-normal.woff2", weight: "400", style: "normal" },
    { path: "./fonts/eb-garamond-latin-400-italic.woff2", weight: "400", style: "italic" },
    { path: "./fonts/eb-garamond-latin-500-normal.woff2", weight: "500", style: "normal" },
    { path: "./fonts/eb-garamond-latin-500-italic.woff2", weight: "500", style: "italic" },
    { path: "./fonts/eb-garamond-latin-600-normal.woff2", weight: "600", style: "normal" },
    { path: "./fonts/eb-garamond-latin-600-italic.woff2", weight: "600", style: "italic" },
  ],
  variable: "--font-display",
  display: "swap",
});

const hanken = localFont({
  src: [
    { path: "./fonts/hanken-grotesk-latin-400-normal.woff2", weight: "400", style: "normal" },
    { path: "./fonts/hanken-grotesk-latin-500-normal.woff2", weight: "500", style: "normal" },
    { path: "./fonts/hanken-grotesk-latin-600-normal.woff2", weight: "600", style: "normal" },
    { path: "./fonts/hanken-grotesk-latin-700-normal.woff2", weight: "700", style: "normal" },
  ],
  variable: "--font-sans",
  display: "swap",
});

export const metadata: Metadata = {
  title: "Aethr Flow | Say it messy. Get it clean.",
  description:
    "Offline dictation for Windows. Hold Caps Lock, say what you mean, and cleaned-up text lands at your cursor. No account, no upload, free during beta.",
  applicationName: "Aethr Flow",
  keywords: [
    "offline dictation",
    "voice to text",
    "Windows dictation",
    "local speech to text",
    "private dictation",
    "Whisper",
    "Aethr Flow",
  ],
  openGraph: {
    title: "Aethr Flow | Say it messy. Get it clean.",
    description:
      "Offline dictation for Windows. Hold Caps Lock, speak, and cleaned-up text lands where your cursor is. Your voice never leaves your PC.",
    siteName: "Aethr Flow",
    type: "website",
  },
  twitter: {
    card: "summary",
    title: "Aethr Flow | Say it messy. Get it clean.",
    description:
      "Offline dictation for Windows. Hold Caps Lock, speak, and cleaned-up text lands where your cursor is.",
  },
};

export const viewport: Viewport = {
  themeColor: "#f4ede2",
  width: "device-width",
  initialScale: 1,
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" data-theme="paper" className={`${garamond.variable} ${hanken.variable}`}>
      <head>
        <noscript>
          <style>{`.reveal{opacity:1!important;transform:none!important}`}</style>
        </noscript>
      </head>
      <body>{children}</body>
    </html>
  );
}
