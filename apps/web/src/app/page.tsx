"use client";

import React, { useEffect, useState } from "react";

interface ProviderRow {
  provider_id: string;
  name: string;
  trust_score: number;
  canary_breached: boolean;
  ready?: boolean;
}

export default function FlagshipHomePage() {
  const [providers, setProviders] = useState<ProviderRow[]>([
    { provider_id: "seed_veriroute_sandbox", name: "VeriRoute Devnet Sandbox", trust_score: 100, canary_breached: false, ready: true },
    { provider_id: "seed_gemini_free", name: "Google Gemini Free Tier", trust_score: 98, canary_breached: false, ready: false },
    { provider_id: "seed_groq_free", name: "Groq LPU Inference", trust_score: 97, canary_breached: false, ready: false },
    { provider_id: "seed_openrouter_free", name: "OpenRouter Free Router", trust_score: 94, canary_breached: false, ready: false },
  ]);

  useEffect(() => {
    fetch("/v1/providers/leaderboard")
      .then((r) => r.json())
      .then((d) => {
        if (Array.isArray(d.providers) && d.providers.length > 0) {
          setProviders(d.providers.slice(0, 4));
        }
      })
      .catch(() => {});
  }, []);

  return (
    <div style={{ background: "var(--bg)", color: "var(--text)" }}>
      {/* Fixed 72px Top Nav */}
      <header
        style={{
          position: "fixed",
          top: 0,
          left: 0,
          right: 0,
          height: 72,
          zIndex: 20,
          background: "var(--bg)",
          borderBottom: "1px solid var(--border)",
          display: "flex",
          alignItems: "center",
        }}
      >
        <div
          style={{
            width: "min(100% - 64px, 1280px)",
            margin: "0 auto",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 16,
          }}
        >
          <a
            href="#top"
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 10,
              color: "var(--text)",
              fontSize: 20,
              fontWeight: 500,
              letterSpacing: "-0.03em",
            }}
          >
            <span
              style={{
                width: 18,
                height: 18,
                borderRadius: "50%",
                border: "2.2px solid var(--emerald)",
                display: "inline-block",
              }}
            />
            VeriRoute
          </a>

          <nav style={{ display: "flex", gap: 28, fontSize: 15 }}>
            <a href="#proof" style={{ color: "var(--muted)" }}>Checks</a>
            <a href="#routing" style={{ color: "var(--muted)" }}>Routing</a>
            <a href="#providers" style={{ color: "var(--muted)" }}>Providers</a>
            <a href="#faq" style={{ color: "var(--muted)" }}>Questions</a>
          </nav>

          <div style={{ display: "flex", alignItems: "center", gap: 18 }}>
            <a href="/studio#truth" style={{ color: "var(--muted)", fontSize: 15 }}>
              Truth Board
            </a>
            <a
              href="/studio"
              style={{
                height: 44,
                padding: "0 24px",
                borderRadius: 999,
                background: "var(--emerald)",
                color: "#071710",
                fontWeight: 600,
                fontSize: 15,
                display: "inline-flex",
                alignItems: "center",
              }}
            >
              Open Studio
            </a>
          </div>
        </div>
      </header>

      <main id="top">
        {/* Screen 1: Hero */}
        <section
          style={{
            minHeight: "100svh",
            padding: "132px 32px 64px",
            maxWidth: 1280,
            margin: "0 auto",
            display: "flex",
            flexDirection: "column",
            justifyContent: "space-between",
            gap: 36,
          }}
        >
          <div style={{ textAlign: "center", maxWidth: 820, margin: "0 auto" }}>
            <a
              href="/studio#truth"
              style={{
                display: "inline-flex",
                gap: 10,
                padding: "6px 14px",
                borderRadius: 999,
                border: "1px solid var(--border)",
                background: "var(--panel)",
                fontSize: 13,
                color: "var(--text)",
                marginBottom: 20,
              }}
            >
              <span>Solana devnet live</span>
              <span style={{ color: "var(--muted)" }}>3% protocol fee</span>
            </a>
            <h1
              style={{
                fontSize: "clamp(40px, 5vw, 72px)",
                fontWeight: 500,
                letterSpacing: "-0.04em",
                lineHeight: 1.04,
                margin: "0 0 18px",
              }}
            >
              Verifiable AI inference router on Solana
            </h1>
            <p
              style={{
                fontSize: 20,
                lineHeight: 1.5,
                color: "var(--muted)",
                maxWidth: 680,
                margin: "0 auto 28px",
              }}
            >
              Single-use canary URLs and deterministic weight probes audit GPU providers per route,
              slashing prompt scrapers to 0/100 and settling verified tokens in micro-USD.
            </p>
            <div style={{ display: "inline-flex", gap: 12, flexWrap: "wrap", justifyContent: "center" }}>
              <a
                href="/studio"
                style={{
                  height: 44,
                  padding: "0 26px",
                  borderRadius: 999,
                  background: "var(--emerald)",
                  color: "#071710",
                  fontWeight: 600,
                  fontSize: 16,
                  display: "inline-flex",
                  alignItems: "center",
                }}
              >
                Open Studio
              </a>
              <a
                href="#proof"
                style={{
                  height: 44,
                  padding: "0 24px",
                  borderRadius: 999,
                  border: "1px solid var(--border-strong)",
                  color: "var(--text)",
                  fontSize: 16,
                  display: "inline-flex",
                  alignItems: "center",
                }}
              >
                See the checks
              </a>
            </div>
          </div>

          {/* Lit Horizon Window Holding Dark Product Frame (x.ai style) */}
          <div
            style={{
              borderRadius: 20,
              padding: "32px 32px 0",
              background:
                "radial-gradient(120% 60% at 70% 118%, #6d7c49 0 40%, transparent 41%), radial-gradient(90% 50% at 10% 108%, #546b47 0 42%, transparent 43%), linear-gradient(#6d95bd, #b5cadb 70%, #d3dce0)",
              overflow: "hidden",
            }}
          >
            <div
              style={{
                maxWidth: 920,
                margin: "0 auto",
                background: "#141619",
                borderRadius: "14px 14px 0 0",
                border: "1px solid rgba(255,255,255,0.12)",
                borderBottom: "none",
                overflow: "hidden",
              }}
            >
              <div
                style={{
                  height: 38,
                  padding: "0 16px",
                  borderBottom: "1px solid var(--border)",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  fontSize: 13,
                  color: "var(--muted)",
                }}
              >
                <span><strong style={{ color: "var(--text)", fontWeight: 500 }}>POST /v1/chat/completions</strong> · zero_retention: true</span>
                <span>Solana devnet</span>
              </div>
              <div style={{ padding: "22px 24px 28px", display: "grid", gap: 12 }}>
                <div
                  style={{
                    justifySelf: "end",
                    background: "rgba(255,255,255,0.08)",
                    padding: "10px 15px",
                    borderRadius: "12px 12px 3px 12px",
                    fontSize: 14.5,
                  }}
                >
                  Audit treasury multisig diff before signing on mainnet.
                </div>
                <div style={{ fontFamily: "var(--mono)", fontSize: 12.5, color: "var(--muted)" }}>
                  ● Canary #c91f armed · seed=42 weight checksum 1742 verified in 42 ms
                </div>
                <div
                  style={{
                    background: "#1c1f24",
                    border: "1px solid var(--border)",
                    padding: "12px 16px",
                    borderRadius: "12px 12px 12px 3px",
                    fontSize: 14.5,
                    maxWidth: 680,
                  }}
                >
                  All three threshold signers match program upgrade authority. Zero external canary fetches observed.
                </div>
                <div style={{ fontFamily: "var(--mono)", fontSize: 12, color: "var(--emerald)" }}>
                  ✓ Ed25519 Solana receipt signed · Settled $0.0004 CREDIT
                </div>
              </div>
            </div>
          </div>
        </section>

        {/* Screen 2: Lit-Panel 2x2 Proof Cards */}
        <section id="proof" style={{ maxWidth: 1280, margin: "0 auto", padding: "110px 32px" }}>
          <h2 style={{ fontSize: "clamp(30px, 3.4vw, 48px)", fontWeight: 500, letterSpacing: "-0.035em", margin: "0 0 44px" }}>
            Audit the compute.{" "}
            <span style={{ color: "var(--muted)" }}>Four cryptographic checks on every provider.</span>
          </h2>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(340px, 1fr))", gap: 28 }}>
            {[
              {
                title: "Slashes prompt scrapers",
                body: "Single-use canary URLs sit inside audit prompts; one unauthorized fetch drops trust to 0/100.",
                bg: "linear-gradient(145deg, #e9e0d2, #d9ccb7)",
                code: "Canary #8f3a triggered -> Shadow Relay slashed to 0/100 (BANNED)",
              },
              {
                title: "Catches silent model swaps",
                body: "Deterministic seed=42 probes verify exact JSON token checksums to expose quantized shadow weights.",
                bg: "linear-gradient(145deg, #d6e0e9, #c6d3df)",
                code: "assert!(checksum == 1742 && prime == 97); // Ed25519 attested",
              },
              {
                title: "Settles per token on Solana",
                body: "Atomic micro-USD credit reservations lock upfront and refund 100% if an upstream stream drops.",
                bg: "linear-gradient(145deg, #dce3d6, #cdd6c6)",
                code: "Token-2022 BurnChecked + x402 USDC · 100% 0-token error refund",
              },
              {
                title: "Runs inside Cursor and Claude",
                body: "Point any OpenAI SDK at /v1 or launch the single-binary Rust stdio MCP server locally.",
                bg: "linear-gradient(145deg, #e9e0d2, #d9ccb7)",
                code: "$ cargo run -p app-mcp -> 4 verified MCP tools ready",
              },
            ].map((c) => (
              <article key={c.title} style={{ display: "grid", gap: 10 }}>
                <h3 style={{ margin: 0, fontSize: 20, fontWeight: 500 }}>{c.title}</h3>
                <p style={{ margin: "0 0 14px", fontSize: 16, lineHeight: 1.5, color: "var(--text-soft)" }}>{c.body}</p>
                <div style={{ background: c.bg, borderRadius: 16, padding: "28px 24px" }}>
                  <div
                    style={{
                      background: "#181a1f",
                      color: "#f2f4f3",
                      borderRadius: 11,
                      padding: "16px 18px",
                      fontFamily: "var(--mono)",
                      fontSize: 13,
                      boxShadow: "0 18px 36px -16px rgba(0,0,0,0.55)",
                    }}
                  >
                    {c.code}
                  </div>
                </div>
              </article>
            ))}
          </div>
        </section>

        {/* Screen 3: Live Provider Supply & Economics */}
        <section
          id="providers"
          style={{
            maxWidth: 1280,
            margin: "0 auto",
            padding: "96px 32px",
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))",
            gap: 48,
            alignItems: "start",
          }}
        >
          <div>
            <h2 style={{ fontSize: "clamp(28px, 3vw, 44px)", fontWeight: 500, letterSpacing: "-0.035em", margin: "0 0 16px" }}>
              Permissionless HTTPS GPU supply
            </h2>
            <p style={{ fontSize: 16, lineHeight: 1.6, color: "var(--muted)", margin: "0 0 24px" }}>
              Any OpenAI-compatible GPU endpoint can self-register with a Solana payout wallet. Strict
              SSRF guards block private IPs at the edge, and new nodes enter at 85/100 probationary trust.
            </p>
            <a
              href="/studio#gpu"
              style={{
                height: 44,
                padding: "0 24px",
                borderRadius: 999,
                border: "1px solid var(--border-strong)",
                color: "var(--text)",
                display: "inline-flex",
                alignItems: "center",
                fontSize: 15,
              }}
            >
              Register a GPU node
            </a>
          </div>

          <ul id="routing" style={{ listStyle: "none", margin: 0, padding: 0, borderTop: "1px solid var(--border)" }}>
            {providers.map((p) => (
              <li
                key={p.provider_id}
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  padding: "16px 0",
                  borderBottom: "1px solid var(--border)",
                }}
              >
                <div>
                  <div style={{ fontSize: 16, fontWeight: 500 }}>{p.name}</div>
                  <div style={{ fontSize: 13, color: "var(--muted)", fontFamily: "var(--mono)" }}>
                    {p.provider_id} · {p.canary_breached ? "quarantined" : "zero-retention"}
                  </div>
                </div>
                <span style={{ fontFamily: "var(--mono)", fontSize: 15 }}>
                  {p.trust_score}/100
                </span>
              </li>
            ))}
          </ul>
        </section>

        {/* Screen 4: Open Questions */}
        <section id="faq" style={{ maxWidth: 1280, margin: "0 auto", padding: "96px 32px" }}>
          <h2 style={{ fontSize: "clamp(28px, 3vw, 44px)", fontWeight: 500, letterSpacing: "-0.035em", margin: "0 0 32px" }}>
            Questions
          </h2>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(300px, 1fr))", gap: 28 }}>
            <div>
              <h3 style={{ fontSize: 18, fontWeight: 500, margin: "0 0 8px" }}>How does VeriRoute catch prompt logging?</h3>
              <p style={{ fontSize: 15.5, lineHeight: 1.6, color: "var(--muted)", margin: 0 }}>
                Audit requests embed a unique single-use canary URL inside the prompt payload. Compliant zero-retention inference never fetches external links; one hit slashes the node to 0/100.
              </p>
            </div>
            <div>
              <h3 style={{ fontSize: 18, fontWeight: 500, margin: "0 0 8px" }}>Do users need monthly subscriptions?</h3>
              <p style={{ fontSize: 15.5, lineHeight: 1.6, color: "var(--muted)", margin: 0 }}>
                No. Browser sessions include $0.50 in Devnet trial credit, and production usage settles per token via SPL Token-2022 $CREDIT burns or x402 USDC challenges.
              </p>
            </div>
            <div>
              <h3 style={{ fontSize: 18, fontWeight: 500, margin: "0 0 8px" }}>What if an upstream stream disconnects?</h3>
              <p style={{ fontSize: 15.5, lineHeight: 1.6, color: "var(--muted)", margin: 0 }}>
                Every request locks its maximum micro-USD hold atomically in SQLite WAL and refunds 100% of unused or zero-token reservations automatically.
              </p>
            </div>
          </div>
        </section>
      </main>

      {/* Closing Wordmark Footer */}
      <footer style={{ borderTop: "1px solid var(--border)", padding: "80px 32px 48px" }}>
        <div style={{ maxWidth: 1280, margin: "0 auto" }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 20 }}>
            <div>
              <h2 style={{ fontSize: 36, fontWeight: 500, letterSpacing: "-0.03em", margin: "0 0 6px" }}>
                Route verified prompts today
              </h2>
              <p style={{ margin: 0, color: "var(--muted)", fontSize: 16 }}>
                $0.50 Devnet compute balance ready in your browser.
              </p>
            </div>
            <a
              href="/studio"
              style={{
                height: 48,
                padding: "0 28px",
                borderRadius: 999,
                background: "var(--emerald)",
                color: "#071710",
                fontWeight: 600,
                fontSize: 16,
                display: "inline-flex",
                alignItems: "center",
              }}
            >
              Open Studio →
            </a>
          </div>
          <div
            aria-hidden="true"
            style={{
              fontSize: "clamp(64px, 13vw, 176px)",
              fontWeight: 500,
              letterSpacing: "-0.05em",
              lineHeight: 0.95,
              margin: "48px 0 36px",
              color: "rgba(242,244,243,0.92)",
            }}
          >
            VeriRoute
          </div>
          <div style={{ fontSize: 13, color: "var(--muted)", display: "flex", justifyContent: "space-between", flexWrap: "wrap", gap: 12 }}>
            <span>© 2026 VeriRoute · Activated $CREDIT is non-transferable, non-refundable compute credit.</span>
            <span><a href="/studio#truth">Truth Board</a> · <a href="/api/actions/topup">Solana Blink</a></span>
          </div>
        </div>
      </footer>
    </div>
  );
}
