export function WindowsGlyph({ className = "" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 20 20" aria-hidden="true" width="16" height="16">
      <path
        fill="currentColor"
        d="M2.5 4.1 9.2 3.2v6.1H2.5V4.1Zm7.6-1 7.4-1v7.2h-7.4V3.1ZM2.5 10.2h6.7v6.1l-6.7-.9v-5.2Zm7.6 0h7.4v7.2l-7.4-1v-6.2Z"
      />
    </svg>
  );
}

export function ArrowRight({ className = "" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
      <path
        d="M3.5 10h12m0 0-4.6-4.6M15.5 10l-4.6 4.6"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function ArrowDown({ className = "" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
      <path
        d="M10 3.5v12m0 0 4.6-4.6M10 15.5 5.4 10.9"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function Tick({ className = "" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
      <path
        d="M3.5 10.6 8 15l8.5-10"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function PlayIcon({ className = "" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 20 20" width="14" height="14" aria-hidden="true">
      <path fill="currentColor" d="M6.5 3.8 16 10l-9.5 6.2V3.8Z" />
    </svg>
  );
}

export function ReplayIcon({ className = "" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 20 20" width="14" height="14" aria-hidden="true">
      <path
        d="M4.2 7.2A6.4 6.4 0 1 1 3.8 12M4.2 7.2V3.4m0 3.8h3.8"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function GitHubIcon({ className = "" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
      <path
        fill="currentColor"
        d="M12 2C6.5 2 2 6.6 2 12.2c0 4.5 2.9 8.3 6.8 9.7.5.1.7-.2.7-.5v-1.8c-2.8.6-3.4-1.2-3.4-1.2-.5-1.2-1.1-1.5-1.1-1.5-.9-.6.1-.6.1-.6 1 .1 1.5 1 1.5 1 .9 1.6 2.4 1.1 2.9.9.1-.7.3-1.1.6-1.4-2.2-.3-4.6-1.1-4.6-5 0-1.1.4-2 1-2.7-.1-.3-.4-1.3.1-2.7 0 0 .8-.3 2.8 1a9.5 9.5 0 0 1 5 0c1.9-1.3 2.7-1 2.7-1 .5 1.4.2 2.4.1 2.7.6.7 1 1.6 1 2.7 0 3.9-2.3 4.7-4.6 5 .4.3.7.9.7 1.9v2.8c0 .3.2.6.7.5 4-1.4 6.8-5.2 6.8-9.7C22 6.6 17.5 2 12 2Z"
      />
    </svg>
  );
}

export function Keycap({
  children = "Caps Lock",
  className = "",
}: {
  children?: React.ReactNode;
  className?: string;
}) {
  return <span className={`keycap ${className}`.trim()}>{children}</span>;
}
