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
            d="M12 2.5 4.5 6v6.2c0 4.4 3 7.6 7.5 9.3 4.5-1.7 7.5-4.9 7.5-9.3V6L12 2.5Z"
            stroke="var(--green)"
            strokeWidth="1.6"
          />
          <path
            d="m8.6 11.9 2.4 2.4 4.5-4.7"
            stroke="var(--green)"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
        VeriRoute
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
