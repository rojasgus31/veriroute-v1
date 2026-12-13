"use client";

import { SunRouteLogo } from "@/components/SunRouteLogo";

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
        <SunRouteLogo size={24} />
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
