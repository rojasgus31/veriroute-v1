"use client";

export type GatewayStatus = "loading" | "live" | "offline";

const label: Record<GatewayStatus, string> = {
  loading: "Connecting…",
  live: "Gateway live",
  offline: "Gateway offline",
};

export function SiteHeader({ status }: { status?: GatewayStatus }) {
  return (
    <header className="topbar">
      <a className="brand" href="/">
        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M4.85 12.88A7.2 7.2 0 0 1 12.88 4.85M19.15 11.12A7.2 7.2 0 0 1 11.12 19.15"
            stroke="currentColor"
            strokeWidth="2.1"
            strokeLinecap="round"
          />
          <path
            d="M5.5 18.5 18.5 5.5"
            stroke="var(--green)"
            strokeWidth="2.1"
            strokeLinecap="round"
          />
          <path
            d="M5.8 13.8 13.8 5.8M10.2 18.2 18.2 10.2"
            stroke="var(--green)"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
        </svg>
        SunRoute
      </a>
      <nav className="nav" aria-label="Main">
        <a href="/">Overview</a>
        <a href="/dashboard">Credits</a>
        <a href="/providers/new">For providers</a>
        {status && (
          <span className={`status ${status}`}>
            <span className="status-dot" aria-hidden="true" />
            {label[status]}
          </span>
        )}
      </nav>
    </header>
  );
}
