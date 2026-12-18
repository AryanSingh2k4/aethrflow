import * as React from "react";
import { motion } from "framer-motion";
import clsx from "clsx";
import type { Fix, FixKind, Hotkey } from "@/lib/types";
import { hotkeyParts } from "@/lib/format";
import "./ui.css";

/* ------------------------------------------------------------------ */
/* Button                                                              */
/* ------------------------------------------------------------------ */

type ButtonVariant = "primary" | "solid" | "secondary" | "ghost" | "danger";
type ButtonSize = "sm" | "md" | "lg";

export interface ButtonProps extends React.ComponentProps<"button"> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  block?: boolean;
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ variant = "secondary", size = "md", block, className, ...rest }, ref) => (
    <button
      ref={ref}
      className={clsx(
        "btn",
        `btn--${variant}`,
        size !== "md" && `btn--${size}`,
        block && "btn--block",
        className
      )}
      {...rest}
    />
  )
);
Button.displayName = "Button";

export function IconButton({
  className,
  ...rest
}: React.ComponentProps<"button">) {
  return <button className={clsx("icon-btn", className)} {...rest} />;
}

/* ------------------------------------------------------------------ */
/* Switch                                                              */
/* ------------------------------------------------------------------ */

export function Switch({
  on,
  onChange,
  disabled,
  label,
}: {
  on: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  label?: string;
}) {
  return (
    <motion.span
      className="switch"
      data-on={on}
      data-disabled={disabled}
      role="switch"
      aria-checked={on}
      aria-label={label}
      tabIndex={0}
      onClick={() => !disabled && onChange(!on)}
      onKeyDown={(e) => {
        if (e.key === " " || e.key === "Enter") {
          e.preventDefault();
          if (!disabled) onChange(!on);
        }
      }}
    >
      <motion.span
        className="switch__thumb"
        animate={{ x: on ? 18 : 0 }}
        transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
      />
    </motion.span>
  );
}

/* ------------------------------------------------------------------ */
/* Keycaps                                                             */
/* ------------------------------------------------------------------ */

export function Kbd({
  children,
  light,
}: {
  children: React.ReactNode;
  light?: boolean;
}) {
  return <kbd className={clsx("kbd", light && "kbd--light")}>{children}</kbd>;
}

export function HotkeyKeys({
  hotkey,
  light,
}: {
  hotkey: Hotkey;
  light?: boolean;
}) {
  return (
    <span className="row gap-1" style={{ gap: 3 }}>
      {hotkeyParts(hotkey).map((p) => (
        <Kbd key={p} light={light}>
          {p}
        </Kbd>
      ))}
    </span>
  );
}

/* ------------------------------------------------------------------ */
/* Chips                                                               */
/* ------------------------------------------------------------------ */

export function Chip({
  children,
  tone,
  dot,
}: {
  children: React.ReactNode;
  tone?: string;
  dot?: boolean;
}) {
  return (
    <span className={clsx("chip", tone && `chip--${tone}`)}>
      {dot && <span className="chip__dot" />}
      {children}
    </span>
  );
}

const FIX_TONE: Record<FixKind, string> = {
  filler: "filler",
  correction: "correction",
  repetition: "repetition",
  number: "number",
  dictionary: "dictionary",
  command: "command",
  punctuation: "punctuation",
};

export function FixChip({ fix }: { fix: Fix }) {
  return (
    <span className={clsx("chip", `chip--${FIX_TONE[fix.kind]}`)} title={fix.detail}>
      <span className="chip__dot" />
      {fix.label}
    </span>
  );
}

export function Badge({
  children,
  tone,
}: {
  children: React.ReactNode;
  tone?: "live" | "ok" | "brand";
}) {
  return (
    <span className={clsx("badge", tone && `badge--${tone}`)}>{children}</span>
  );
}

/**
 * The one playful device (DESIGN.md §5): a flat paper sticker with a hard
 * offset shadow, tilted. Only for status.
 */
export function Sticker({
  children,
  tone = "neutral",
  tilt = "left",
}: {
  children: React.ReactNode;
  tone?: "neutral" | "listen" | "cleaned" | "blocked";
  tilt?: "left" | "right" | "none";
}) {
  return (
    <span
      className={clsx(
        "sticker",
        tone !== "neutral" && `sticker--${tone}`,
        tilt === "right" && "sticker--tilt-right",
        tilt === "none" && "sticker--flat"
      )}
    >
      {children}
    </span>
  );
}

/* ------------------------------------------------------------------ */
/* Card / layout                                                       */
/* ------------------------------------------------------------------ */

export function Card({
  children,
  pad,
  hover,
  className,
  ...rest
}: React.ComponentProps<"div"> & { pad?: boolean; hover?: boolean }) {
  return (
    <div
      className={clsx("card", pad && "card--pad", hover && "card--hover", className)}
      {...rest}
    >
      {children}
    </div>
  );
}

export function SettingRow({
  title,
  desc,
  children,
}: {
  title: React.ReactNode;
  desc?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div className="setting-row">
      <div className="setting-row__text">
        <span className="setting-row__title">{title}</span>
        {desc && <span className="setting-row__desc">{desc}</span>}
      </div>
      <div className="row gap-3" style={{ flexShrink: 0 }}>
        {children}
      </div>
    </div>
  );
}

export function Stat({ value, label }: { value: React.ReactNode; label: string }) {
  return (
    <div className="stat">
      <span className="stat__value tnum">{value}</span>
      <span className="stat__label">{label}</span>
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* Field                                                               */
/* ------------------------------------------------------------------ */

export function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <label className="field">
      <span className="field__label">{label}</span>
      {children}
      {hint && <span className="field__hint">{hint}</span>}
    </label>
  );
}

export const Input = React.forwardRef<
  HTMLInputElement,
  React.ComponentProps<"input">
>((props, ref) => <input ref={ref} className="input" {...props} />);
Input.displayName = "Input";

export function Textarea(props: React.ComponentProps<"textarea">) {
  return <textarea className="input textarea" {...props} />;
}

/* ------------------------------------------------------------------ */
/* Segmented control                                                   */
/* ------------------------------------------------------------------ */

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  ariaLabel?: string;
}) {
  const id = React.useId();
  return (
    <div className="seg" role="tablist" aria-label={ariaLabel}>
      {options.map((o) => {
        const active = o.value === value;
        return (
          <button
            key={o.value}
            role="tab"
            aria-selected={active}
            className="seg__item"
            data-active={active}
            onClick={() => onChange(o.value)}
          >
            {active && (
              <motion.span
                layoutId={`seg-${id}`}
                className="seg__pill"
                transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
              />
            )}
            <span className="seg__label">{o.label}</span>
          </button>
        );
      })}
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* Empty state                                                         */
/* ------------------------------------------------------------------ */

export function EmptyState({
  icon,
  title,
  body,
  action,
}: {
  icon: React.ReactNode;
  title: string;
  body?: string;
  action?: React.ReactNode;
}) {
  return (
    <div className="empty">
      <div className="empty__icon">{icon}</div>
      <span className="empty__title">{title}</span>
      {body && <p className="empty__body">{body}</p>}
      {action && <div style={{ marginTop: 12 }}>{action}</div>}
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* Section header                                                      */
/* ------------------------------------------------------------------ */

export function SectionHeader({
  eyebrow,
  title,
  desc,
  action,
}: {
  eyebrow?: string;
  title: string;
  desc?: string;
  action?: React.ReactNode;
}) {
  return (
    <div
      className="row between"
      style={{ alignItems: "flex-end", marginBottom: 20, gap: 16 }}
    >
      <div className="col" style={{ gap: 4 }}>
        {eyebrow && <span className="eyebrow">{eyebrow}</span>}
        <h2 className="h1" style={{ fontSize: 24 }}>
          {title}
        </h2>
        {desc && (
          <p className="muted" style={{ fontSize: 13, maxWidth: 560, lineHeight: 1.5 }}>
            {desc}
          </p>
        )}
      </div>
      {action}
    </div>
  );
}
