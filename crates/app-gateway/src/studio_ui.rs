use std::sync::Arc;

use axum::{extract::State, response::Html};

use crate::{blinks_and_ui::xml_escape, AppState};

pub async fn studio_workspace_handler(State(state): State<Arc<AppState>>) -> Html<String> {
    let b = state.brand();

    let html = format!(
        r##"<!DOCTYPE html>
<html lang="en" class="dark">
<head>
  <meta charset="utf-8"/>
  <meta name="viewport" content="width=device-width, initial-scale=1"/>
  <title>{app_name} Studio — Verified AI Chat &amp; Shadow API Truth Board</title>
  <link rel="icon" href="/favicon.svg" type="image/svg+xml"/>
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link href="https://fonts.googleapis.com/css2?family=Geist:wght@400..700&family=Geist+Mono:wght@400..500&display=swap" rel="stylesheet">
  <style>
    :root {{
      --bg: #0b0c0e;
      --rail: #111317;
      --surface: #15181d;
      --surface-2: #1b1f26;
      --border: rgba(255, 255, 255, 0.08);
      --border-strong: rgba(255, 255, 255, 0.16);
      --ink: #f2f4f3;
      --soft: #c9d1d9;
      --muted: #8e959e;
      --emerald: #00e599;
      --emerald-dim: rgba(0, 229, 153, 0.11);
      --cyan: #38bdf8;
      --cyan-dim: rgba(56, 189, 248, 0.12);
      --amber: #f59e0b;
      --amber-dim: rgba(245, 158, 11, 0.14);
      --crimson: #ff3b5c;
      --crimson-dim: rgba(255, 59, 92, 0.13);
      --sans: "Geist", -apple-system, BlinkMacSystemFont, sans-serif;
      --mono: "Geist Mono", ui-monospace, SFMono-Regular, Menlo, monospace;
    }}
    * {{ box-sizing: border-box; }}
    html, body {{
      margin: 0;
      padding: 0;
      height: 100%;
      background: var(--bg);
      color: var(--ink);
      font-family: var(--sans);
      -webkit-font-smoothing: antialiased;
    }}
    a {{ color: var(--emerald); text-decoration: none; }}

    .app-shell {{
      display: grid;
      grid-template-columns: 256px minmax(0, 1fr);
      height: 100svh;
      overflow: hidden;
    }}
    @media (max-width: 860px) {{
      .app-shell {{
        grid-template-columns: 1fr;
        height: auto;
        min-height: 100svh;
        overflow: visible;
      }}
    }}

    .rail {{
      background: var(--rail);
      border-right: 1px solid var(--border);
      padding: 18px 14px;
      display: flex;
      flex-direction: column;
      justify-content: space-between;
      gap: 16px;
    }}
    .rail-brand {{
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 4px 8px 14px;
      border-bottom: 1px solid var(--border);
    }}
    .rail-logo {{
      display: inline-flex;
      align-items: center;
      gap: 10px;
      color: var(--ink);
      font-weight: 600;
      font-size: 16px;
      letter-spacing: -0.02em;
    }}
    .ring-mark {{
      width: 18px;
      height: 18px;
      border-radius: 50%;
      border: 2.2px solid var(--emerald);
      display: inline-block;
    }}
    .cluster-chip {{
      font-family: var(--mono);
      font-size: 11px;
      padding: 2px 7px;
      border-radius: 99px;
      background: var(--emerald-dim);
      color: var(--emerald);
    }}

    .rail-nav {{
      display: grid;
      gap: 4px;
      margin-top: 12px;
    }}
    .nav-item {{
      width: 100%;
      text-align: left;
      background: transparent;
      border: 1px solid transparent;
      color: var(--muted);
      padding: 10px 12px;
      border-radius: 10px;
      font-family: var(--sans);
      font-size: 14px;
      font-weight: 500;
      cursor: pointer;
      display: flex;
      align-items: center;
      justify-content: space-between;
      transition: background 0.14s ease, color 0.14s ease;
    }}
    .nav-item:hover {{
      color: var(--ink);
      background: rgba(255, 255, 255, 0.03);
    }}
    .nav-item.active {{
      color: var(--ink);
      background: var(--surface-2);
      border-color: var(--border);
    }}
    .nav-item.active .dot {{
      width: 6px;
      height: 6px;
      border-radius: 50%;
      background: var(--emerald);
    }}

    .rail-foot {{
      display: grid;
      gap: 8px;
      padding-top: 14px;
      border-top: 1px solid var(--border);
    }}
    .vault-mini {{
      background: var(--bg);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 10px 12px;
      font-family: var(--mono);
      font-size: 12px;
    }}
    .vault-mini b {{
      display: block;
      color: var(--emerald);
      font-size: 14px;
      margin-bottom: 2px;
    }}

    button.btn {{
      cursor: pointer;
      border-radius: 999px;
      border: 1px solid var(--border);
      background: var(--surface-2);
      color: var(--ink);
      padding: 9px 15px;
      font-family: var(--sans);
      font-size: 13.5px;
      font-weight: 500;
      transition: transform 0.14s ease, border-color 0.14s ease;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 6px;
    }}
    button.btn:hover {{
      border-color: var(--border-strong);
      transform: translateY(-1px);
    }}
    button.btn-primary {{
      background: var(--emerald);
      color: #06150f;
      border-color: transparent;
      font-weight: 600;
    }}
    button.btn-danger {{
      background: var(--crimson-dim);
      color: var(--crimson);
      border-color: rgba(255, 59, 92, 0.32);
    }}

    .stage-pane {{
      height: 100svh;
      overflow-y: auto;
      display: flex;
      flex-direction: column;
    }}
    @media (max-width: 860px) {{
      .stage-pane {{ height: auto; overflow: visible; }}
    }}

    .topbar {{
      padding: 14px 28px;
      border-bottom: 1px solid var(--border);
      display: flex;
      justify-content: space-between;
      align-items: center;
      gap: 12px;
      flex-wrap: wrap;
    }}
    .topbar-title {{
      font-size: 15px;
      font-weight: 500;
    }}

    .banner {{
      display: none;
      margin: 14px 28px 0;
      padding: 11px 16px;
      border-radius: 10px;
      font-size: 13.5px;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
    }}
    .banner.ok {{ display: flex; background: var(--emerald-dim); border: 1px solid rgba(0,229,153,0.32); }}
    .banner.warn {{ display: flex; background: var(--amber-dim); border: 1px solid rgba(245,158,11,0.35); }}
    .banner.err {{ display: flex; background: var(--crimson-dim); border: 1px solid rgba(255,59,92,0.38); }}

    .view {{
      display: none;
      flex: 1;
      padding: 24px 28px 40px;
      max-width: 1080px;
      width: 100%;
      margin: 0 auto;
    }}
    .view.active {{ display: flex; flex-direction: column; }}

    .model-bar {{
      display: flex;
      gap: 8px;
      overflow-x: auto;
      padding-bottom: 12px;
    }}
    .model-chip {{
      flex: 0 0 auto;
      cursor: pointer;
      padding: 8px 13px;
      border-radius: 12px;
      background: var(--surface);
      border: 1px solid var(--border);
      color: var(--soft);
      font-size: 13px;
      display: flex;
      align-items: center;
      gap: 8px;
    }}
    .model-chip.selected {{
      border-color: var(--emerald);
      background: var(--emerald-dim);
      color: var(--ink);
    }}
    .model-chip img {{ width: 16px; height: 16px; border-radius: 4px; }}

    .chat-stream {{
      flex: 1;
      min-height: 360px;
      overflow-y: auto;
      padding: 18px 0;
      display: flex;
      flex-direction: column;
      gap: 18px;
    }}
    .msg-user {{
      align-self: flex-end;
      max-width: 76%;
      background: var(--surface-2);
      border: 1px solid var(--border);
      padding: 12px 16px;
      border-radius: 16px 16px 4px 16px;
      font-size: 15px;
      line-height: 1.5;
    }}
    .msg-ai {{
      align-self: flex-start;
      max-width: 86%;
      padding: 4px 2px;
      font-size: 15.5px;
      line-height: 1.6;
      white-space: pre-wrap;
    }}
    .receipt-line {{
      margin-top: 8px;
      font-family: var(--mono);
      font-size: 12px;
      color: var(--emerald);
      display: flex;
      flex-wrap: wrap;
      gap: 10px;
    }}

    .composer {{
      background: var(--surface);
      border: 1px solid var(--border-strong);
      border-radius: 18px;
      padding: 10px 12px;
      display: flex;
      align-items: center;
      gap: 10px;
    }}
    .composer input {{
      flex: 1;
      background: transparent;
      border: none;
      color: var(--ink);
      font-family: var(--sans);
      font-size: 15px;
      padding: 6px 8px;
      outline: none;
    }}
    .starter-row {{
      display: flex;
      gap: 8px;
      flex-wrap: wrap;
      margin-bottom: 10px;
    }}
    .starter-pill {{
      cursor: pointer;
      background: transparent;
      border: 1px solid var(--border);
      color: var(--muted);
      border-radius: 99px;
      padding: 5px 12px;
      font-size: 12.5px;
    }}
    .starter-pill:hover {{ color: var(--ink); border-color: var(--border-strong); }}

    .vis-box {{
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 16px;
      padding: 18px 20px;
      margin-bottom: 24px;
    }}
    @keyframes routePulse {{
      from {{ stroke-dashoffset: 56; }}
      to {{ stroke-dashoffset: 0; }}
    }}
    .pulse-line {{
      stroke-dasharray: 10 18;
      animation: routePulse 1.5s linear infinite;
    }}
    .ruled-list {{
      list-style: none;
      padding: 0;
      margin: 0;
      border-top: 1px solid var(--border);
    }}
    .ruled-row {{
      display: flex;
      justify-content: space-between;
      align-items: center;
      gap: 14px;
      flex-wrap: wrap;
      padding: 14px 4px;
      border-bottom: 1px solid var(--border);
    }}
    .receipt-grid {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
      gap: 16px;
      margin-top: 14px;
    }}
    .receipt-item {{
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 12px;
    }}
    .receipt-item img {{
      width: 100%;
      height: auto;
      border-radius: 9px;
      display: block;
      margin-bottom: 10px;
    }}

    .form-card {{
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 16px;
      padding: 24px;
      max-width: 720px;
    }}
    label.lbl {{
      display: block;
      font-size: 13px;
      font-weight: 500;
      color: var(--soft);
      margin-bottom: 6px;
    }}
    input.inp {{
      width: 100%;
      background: var(--bg);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 11px 13px;
      color: var(--ink);
      font-family: var(--sans);
      font-size: 15px;
    }}
    input.inp:focus {{
      outline: none;
      border-color: var(--emerald);
    }}

    .modal {{
      display: none;
      position: fixed;
      inset: 0;
      z-index: 60;
      background: rgba(5, 7, 10, 0.78);
      align-items: center;
      justify-content: center;
      padding: 20px;
    }}
    .modal.open {{ display: flex; }}
    .modal-box {{
      width: 100%;
      max-width: 520px;
      background: var(--surface);
      border: 1px solid var(--border-strong);
      border-radius: 18px;
      padding: 24px;
    }}

    pre.raw-box {{
      background: var(--rail);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 12px;
      font-family: var(--mono);
      font-size: 12px;
      color: var(--soft);
      overflow-x: auto;
    }}

    @media (prefers-reduced-motion: reduce) {{
      *, *::before, *::after {{
        animation-duration: 0.01ms !important;
        transition-duration: 0.01ms !important;
      }}
      .pulse-line {{ animation: none !important; }}
    }}
  </style>
</head>
<body>
  <div class="app-shell">
    <aside class="rail">
      <div>
        <div class="rail-brand">
          <a class="rail-logo" href="/" title="Back to {app_name} home">
            <span class="ring-mark" aria-hidden="true"></span>
            <span>{app_name}</span>
          </a>
          <span class="cluster-chip">{cluster}</span>
        </div>

        <nav class="rail-nav" aria-label="Studio workspace">
          <button class="nav-item active" data-view="chat" onclick="setView('chat')">
            <span>Verified Chat</span><span class="dot"></span>
          </button>
          <button class="nav-item" data-view="truth" onclick="setView('truth')">
            <span>Shadow API Truth Board</span><span class="dot"></span>
          </button>
          <button class="nav-item" data-view="gpu" onclick="setView('gpu')">
            <span>List GPU Node</span><span class="dot"></span>
          </button>
          <button class="nav-item" data-view="credits" onclick="setView('credits')">
            <span>Credits &amp; List GPU</span><span class="dot"></span>
          </button>
        </nav>
      </div>

      <div class="rail-foot">
        <div class="vault-mini">
          <b id="railBalance">$0.5000 {credit_token}</b>
          <span id="railPoints" style="color:var(--cyan);">0 PTS</span> · <a href="/" style="color:var(--muted);">Home</a>
        </div>
        <button class="btn" onclick="toggleKeyModal(true)">+ Live AI Keys</button>
        <button class="btn btn-primary" id="walletBtn" onclick="connectSolanaWallet()">Connect Wallet</button>
      </div>
    </aside>

    <section class="stage-pane">
      <header class="topbar">
        <div class="topbar-title" id="stageTitle">Verified Zero-Retention Chat</div>
        <div style="display:flex;gap:8px;align-items:center;">
          <button class="btn" onclick="resetDemoBoard()">Restore Demo Nodes</button>
        </div>
      </header>

      <div id="statusBanner" class="banner"></div>

      <div id="view-chat" class="view active">
        <div class="model-bar" id="modelBar"></div>
        <select id="modelSelect" style="display:none;"></select>

        <div id="chatLog" class="chat-stream">
          <div class="msg-ai">Pick any Ready model above and send a prompt. Select <b>solroute-demo-paid</b> to watch real-time micro-USD settlement and TGE points accrue, or click <b>+ Live AI Keys</b> on the left rail to paste your free <a href="https://aistudio.google.com/app/apikey" target="_blank" rel="noreferrer">Google AI Studio key</a> for live Gemini 2.5 Flash responses.</div>
        </div>

        <div class="starter-row">
          <button class="starter-pill" onclick="fillPrompt('Explain in 2 crisp sentences how SolRoute catches AI providers that secretly log user prompts.')">How canary traps catch scrapers</button>
          <button class="starter-pill" onclick="fillPrompt('Why do Token-2022 compute credits and x402 micropayments beat monthly AI subscriptions?')">Token-2022 + x402 settlement</button>
          <button class="starter-pill" onclick="fillPrompt('How does seed=42 fingerprinting expose silent model quantization downgrades?')">Deterministic weight probes</button>
        </div>

        <div class="composer">
          <input id="promptInput" placeholder="Message highest-trust verified provider..." value="Explain in 2 crisp sentences how SolRoute catches AI providers that secretly log user prompts." onkeydown="if(event.key==='Enter') sendVerifiedChat()"/>
          <button class="btn btn-primary" id="sendBtn" onclick="sendVerifiedChat()">Send</button>
        </div>

        <details style="margin-top:12px;">
          <summary style="cursor:pointer;font-size:12.5px;color:var(--muted);">Inspect Routing Headers &amp; Settlement JSON</summary>
          <pre class="raw-box" id="rawInspector">// x-provider-id, x-trust-score, x-reservation-id, and x-charged-micros appear here.</pre>
        </details>
      </div>

      <div id="view-truth" class="view">
        <div class="vis-box">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap;margin-bottom:12px;">
            <div>
              <h2 style="margin:0;font-size:18px;font-weight:500;">Live Routing Pulse Visualizer</h2>
              <div style="font-size:13px;color:var(--muted);">Real-time routing lanes across audited providers</div>
            </div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="btn btn-primary" onclick="triggerQuickProbe()">Run Honesty Probe</button>
              <button class="btn btn-danger" onclick="triggerLiveBreachDemo()">Simulate Live Privacy Breach</button>
            </div>
          </div>
          <div id="routingSvgStage" style="overflow-x:auto;"></div>
        </div>

        <h2 style="margin:0 0 10px;font-size:18px;font-weight:500;">Shadow API Truth Board</h2>
        <ul class="ruled-list" id="providersList"></ul>

        <h3 style="margin:28px 0 8px;font-size:16px;font-weight:500;">Signed Solana Audit Receipts (1200×630 SVG)</h3>
        <div id="auditsGallery" class="receipt-grid">
          <div style="color:var(--muted);font-size:13.5px;">Click <b>Test Honesty</b> on any Ready node above to mint an Ed25519 Solana audit card.</div>
        </div>
      </div>

      <div id="view-gpu" class="view">
        <div class="form-card">
          <h2 style="margin:0 0 6px;font-size:20px;font-weight:500;">Onboard External GPU Provider</h2>
          <p style="margin:0 0 20px;font-size:14px;color:var(--muted);">
            Register an OpenAI-compatible HTTPS `/v1` endpoint. Strict SSRF validation blocks loopback, RFC1918 private networks, and cleartext HTTP at the edge.
          </p>
          <form onsubmit="submitGpuProvider(event)" style="display:grid;gap:14px;">
            <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
              <div>
                <label class="lbl" for="regName">Provider Display Name</label>
                <input class="inp" id="regName" required placeholder="Solana H200 DePIN Cluster"/>
              </div>
              <div>
                <label class="lbl" for="regWallet">Solana Payout Wallet</label>
                <input class="inp" id="regWallet" required value="7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU"/>
              </div>
            </div>
            <div>
              <label class="lbl" for="regEndpoint">Public HTTPS Endpoint (/v1)</label>
              <input class="inp" id="regEndpoint" required placeholder="Enter public HTTPS /v1 endpoint"/>
            </div>
            <div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:12px;">
              <div>
                <label class="lbl" for="regSlug">Marketplace Slug</label>
                <input class="inp" id="regSlug" required value="llama-3.3-70b"/>
              </div>
              <div>
                <label class="lbl" for="regUpstream">Upstream Model ID</label>
                <input class="inp" id="regUpstream" required value="meta-llama/Llama-3.3-70B"/>
              </div>
              <div>
                <label class="lbl" for="regPrice">Micros / 1M Tokens</label>
                <input class="inp" id="regPrice" type="number" min="0" required value="120000"/>
              </div>
            </div>
            <div style="display:flex;justify-content:flex-end;margin-top:6px;">
              <button type="submit" class="btn btn-primary">Register GPU Node</button>
            </div>
          </form>
        </div>
      </div>

      <div id="view-credits" class="view">
        <div class="form-card">
          <h2 style="margin:0 0 6px;font-size:20px;font-weight:500;">${credit_token} Vault &amp; Developer MCP Key</h2>
          <p style="margin:0 0 18px;font-size:14px;color:var(--muted);">{credit_terms}</p>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;margin-bottom:18px;">
            <div class="vault-mini"><span style="color:var(--muted);">AVAILABLE CREDIT</span><b id="vaultBalance" style="font-size:22px;margin-top:4px;">$0.5000</b></div>
            <div class="vault-mini"><span style="color:var(--muted);">ACCRUED TGE POINTS</span><b id="vaultPoints" style="font-size:22px;margin-top:4px;color:var(--cyan);">0 PTS</b></div>
          </div>
          <label class="lbl" for="apiKeyInput">Bearer Key for Cursor / Claude Code (`cargo run -p app-mcp`)</label>
          <div style="display:flex;gap:8px;margin-bottom:18px;">
            <input class="inp" id="apiKeyInput" readonly style="font-family:var(--mono);font-size:13px;"/>
            <button type="button" class="btn" onclick="copyApiKey()">Copy</button>
          </div>
          <div style="display:flex;gap:10px;flex-wrap:wrap;">
            <a href="/api/actions/topup" target="_blank" rel="noreferrer"><button type="button" class="btn btn-primary">Inspect Solana Blink Spec</button></a>
            <button type="button" class="btn" onclick="setView('gpu')">Onboard External GPU →</button>
          </div>
        </div>
      </div>
    </section>
  </div>

  <div id="keyModal" class="modal" onclick="if(event.target===this) toggleKeyModal(false)">
    <div class="modal-box">
      <h2 style="margin:0 0 6px;font-size:18px;font-weight:500;">Connect Live Upstream AI Keys</h2>
      <p style="margin:0 0 14px;font-size:13.5px;color:var(--muted);">
        Register a compatible provider under Onboard first. Keys stay in gateway memory until restart.
      </p>
      <div style="display:grid;gap:10px;">
        <div>
          <label class="lbl" for="keyProvider">Provider and destination</label>
          <select class="inp" id="keyProvider" onchange="document.getElementById('providerSecret').value=''"></select>
          <label class="lbl" for="operatorToken">Local operator token</label>
          <input class="inp" id="operatorToken" type="password" autocomplete="off"/>
          <label class="lbl" for="providerSecret">Provider API key</label>
          <input class="inp" id="providerSecret" type="password" autocomplete="off"/>
          <p id="keyError" role="alert"></p>
        </div>
        <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:8px;">
          <button class="btn" onclick="toggleKeyModal(false)">Cancel</button>
          <button class="btn" onclick="saveProviderKeys(true)">Clear key</button>
          <button class="btn btn-primary" onclick="saveProviderKeys(false)">Save &amp; Activate</button>
        </div>
      </div>
    </div>
  </div>

  <script>
    const VIEW_TITLES = {{
      chat: "Verified Zero-Retention Chat",
      truth: "Shadow API Truth Board & Routing Telemetry",
      gpu: "Onboard External GPU Provider",
      credits: "{credit_token} Vault & Developer MCP"
    }};

    let connectedWallet = localStorage.getItem("vr_wallet") || null;
    let sessionApiKey = localStorage.getItem("vr_api_key") || "";
    let cachedProviders = [];
    let cachedModels = [];
    let cachedAudits = [];
    let providerDefaultModels = {{}};

    function setView(v) {{
      if (!VIEW_TITLES[v]) v = "chat";
      document.querySelectorAll(".nav-item").forEach(b => b.classList.toggle("active", b.getAttribute("data-view") === v));
      document.querySelectorAll(".view").forEach(p => p.classList.toggle("active", p.id === "view-" + v));
      document.getElementById("stageTitle").textContent = VIEW_TITLES[v];
      history.replaceState(null, "", "#" + v);
    }}

    function toggleKeyModal(open) {{
      const select = document.getElementById("keyProvider");
      select.replaceChildren(new Option("Choose provider…", ""));
      for (const p of cachedProviders.filter(p => p.provider_id !== "seed_solroute_sandbox")) {{
        const option = new Option(p.name + " — " + p.endpoint_url, p.provider_id);
        option.dataset.endpoint = p.endpoint_url;
        select.add(option);
      }}
      document.getElementById("providerSecret").value = "";
      document.getElementById("operatorToken").value = "";
      document.getElementById("keyError").textContent = "";
      document.getElementById("keyModal").classList.toggle("open", !!open);
    }}

    function esc(s) {{
      return String(s || "").replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");
    }}

    function showBanner(kind, html) {{
      const el = document.getElementById("statusBanner");
      el.className = "banner " + kind;
      el.innerHTML = `<span>${{html}}</span><button class="btn" style="padding:4px 10px;font-size:12px;" onclick="document.getElementById('statusBanner').className='banner'">Dismiss</button>`;
    }}

    function iconForProvider(pid) {{
      if (pid.includes("gemini")) return "/assets/icons/gemini.svg";
      if (pid.includes("groq") || pid.includes("openrouter")) return "/assets/icons/meta.svg";
      return "/assets/icons/solana.svg";
    }}

    function updateBalances(usd, pts) {{
      const u = "$" + Number(usd ?? 0.5).toFixed(4);
      const p = Number(pts ?? 0) + " PTS";
      document.getElementById("railBalance").textContent = u + " {credit_token}";
      document.getElementById("railPoints").textContent = p;
      document.getElementById("vaultBalance").textContent = u;
      document.getElementById("vaultPoints").textContent = p;
    }}

    async function ensureSessionAccount(forceNew) {{
      if (sessionApiKey && !forceNew) {{
        const r = await fetch("/v1/credits/balance", {{ headers: {{ Authorization: "Bearer " + sessionApiKey }} }});
        if (r.ok) {{
          const b = await r.json();
          updateBalances(b.balance_usd, b.points_accrued);
          document.getElementById("apiKeyInput").value = sessionApiKey;
          return;
        }}
      }}
      const res = await fetch("/v1/demo/issue-key", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ owner_wallet: connectedWallet }})
      }});
      const data = await res.json();
      if (data.api_key) {{
        sessionApiKey = data.api_key;
        localStorage.setItem("vr_api_key", sessionApiKey);
        document.getElementById("apiKeyInput").value = sessionApiKey;
        updateBalances(data.balance_usd ?? 0.5, data.points_accrued ?? 0);
      }}
    }}

    function copyApiKey() {{
      const v = document.getElementById("apiKeyInput").value;
      if (!v) return;
      navigator.clipboard?.writeText(v);
      showBanner("ok", "Copied bearer API key to clipboard.");
    }}

    async function connectSolanaWallet() {{
      const provider = window.solana || window.phantom?.solana || window.solflare;
      if (!provider) {{
        showBanner("warn", "No Phantom or Solflare extension detected — your $0.5000 Devnet session is already active.");
        return;
      }}
      try {{
        const resp = await provider.connect();
        connectedWallet = resp.publicKey.toString();
        localStorage.setItem("vr_wallet", connectedWallet);
        document.getElementById("walletBtn").textContent = connectedWallet.slice(0, 4) + "..." + connectedWallet.slice(-4);
        document.getElementById("regWallet").value = connectedWallet;
        await ensureSessionAccount(true);
        showBanner("ok", "Connected wallet <b>" + esc(connectedWallet.slice(0, 6) + "..." + connectedWallet.slice(-4)) + "</b>.");
      }} catch (_e) {{
        showBanner("warn", "Wallet connection cancelled.");
      }}
    }}

    async function saveProviderKeys(clear) {{
      const option = document.getElementById("keyProvider").selectedOptions[0];
      const key = document.getElementById("providerSecret").value.trim();
      const error = document.getElementById("keyError");
      if (!option.value || (!clear && !key)) {{ error.textContent = "Select a provider and enter a key to save."; return; }}
      try {{
        const res = await fetch("/v1/admin/provider-keys", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json", Authorization: "Bearer " + document.getElementById("operatorToken").value }},
        body: JSON.stringify({{
          provider_id: option.value, endpoint_url: option.dataset.endpoint, api_key: clear ? "" : key
        }})
      }});
      if (!res.ok) {{ error.textContent = (await res.json()).error?.message || "Update failed."; return; }}
      toggleKeyModal(false);
      await refreshAll();
      showBanner("ok", clear ? "Provider key cleared." : "Provider key saved.");
      }} catch {{ error.textContent = "Cannot reach gateway."; }}
    }}

    async function resetDemoBoard() {{
      await fetch("/v1/demo/reset-providers", {{ method: "POST" }});
      await refreshAll();
      showBanner("ok", "All seeded nodes restored to 94–100/100 trust.");
    }}

    function selectModel(id) {{
      const sel = document.getElementById("modelSelect");
      if (Array.from(sel.options).some(o => o.value === id)) sel.value = id;
      document.querySelectorAll(".model-chip").forEach(c => c.classList.toggle("selected", c.getAttribute("data-id") === sel.value));
    }}

    function fillPrompt(t) {{
      const inp = document.getElementById("promptInput");
      inp.value = t;
      inp.focus();
    }}

    function addChatMsg(cls, text, receipt) {{
      const log = document.getElementById("chatLog");
      const div = document.createElement("div");
      div.className = cls;
      div.textContent = text;
      if (receipt) {{
        const r = document.createElement("div");
        r.className = "receipt-line";
        r.textContent = receipt;
        div.appendChild(r);
      }}
      log.appendChild(div);
      log.scrollTop = log.scrollHeight;
      return div;
    }}

    async function sendVerifiedChat() {{
      const inp = document.getElementById("promptInput");
      const prompt = inp.value.trim();
      if (!prompt) return;
      const model = document.getElementById("modelSelect").value;
      addChatMsg("msg-user", prompt, null);
      inp.value = "";
      const pending = addChatMsg("msg-ai", "Routing via highest-trust audited node...", null);

      const res = await fetch("/v1/chat/completions", {{
        method: "POST",
        headers: {{
          "Content-Type": "application/json",
          "Authorization": "Bearer " + sessionApiKey
        }},
        body: JSON.stringify({{
          model,
          zero_retention: true,
          messages: [{{ role: "user", content: prompt }}]
        }})
      }});
      const body = await res.json();
      const pid = res.headers.get("x-provider-id") || "none";
      const trust = res.headers.get("x-trust-score") || "-";
      const charged = Number(res.headers.get("x-charged-micros") || "0");
      document.getElementById("rawInspector").textContent = JSON.stringify({{ status: res.status, pid, trust, charged, body }}, null, 2);
      pending.remove();

      if (!res.ok) {{
        addChatMsg("msg-ai", "⚠ " + (body.error?.message || "Request failed"), null);
        if (res.status === 400) toggleKeyModal(true);
        return;
      }}
      const ans = body.choices?.[0]?.message?.content || "(Empty response)";
      const cost = charged === 0 ? "$0.0000 Free" : ("$" + (charged / 1000000).toFixed(4) + " {credit_token}");
      addChatMsg("msg-ai", ans, "✓ " + pid + "  ·  Trust " + trust + "/100  ·  Zero-Retention  ·  " + cost);
      await ensureSessionAccount(false);
    }}

    async function runAudit(pid, name) {{
      const slug = providerDefaultModels[pid] || "solroute-demo-free";
      const res = await fetch("/v1/audits/run", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ provider_id: pid, model_slug: slug, auditor_wallet: connectedWallet }})
      }});
      const data = await res.json();
      if (!res.ok) {{
        showBanner("warn", esc(data.error?.message || "Connect an upstream API key first."));
        return null;
      }}
      await refreshAll();
      showBanner("ok", "<b>" + esc(name) + "</b> verified in " + data.latency_ms + " ms — Ed25519 receipt signed.");
      return data;
    }}

    async function triggerQuickProbe() {{
      const node = cachedProviders.find(p => p.ready && !p.canary_breached);
      if (!node) return showBanner("warn", "Restore demo nodes first.");
      await runAudit(node.provider_id, node.name);
    }}

    async function simulateLeak(path, name) {{
      await fetch(path);
      await refreshAll();
      showBanner("err", "<b>Canary Breach Caught:</b> <b>" + esc(name) + "</b> fetched honeypot URL — slashed to 0/100 and severed.");
    }}

    async function triggerLiveBreachDemo() {{
      let clean = cachedAudits.find(a => !a.canary_breached);
      if (!clean) {{
        const target = cachedProviders.find(p => p.ready && !p.canary_breached);
        if (!target) return showBanner("warn", "All ready nodes already quarantined — click Restore Demo Nodes.");
        const created = await runAudit(target.provider_id, target.name);
        if (!created?.canary_trap_path) return;
        return simulateLeak(created.canary_trap_path, target.name);
      }}
      await simulateLeak(clean.canary_trap_path, clean.provider_name);
    }}

    function renderVisualizer() {{
      const stage = document.getElementById("routingSvgStage");
      const lanes = cachedProviders.slice(0, 5);
      const h = Math.max(250, lanes.length * 54 + 44);
      const mid = Math.round(h / 2);
      let paths = "", boxes = "";
      lanes.forEach((p, i) => {{
        const y = 42 + i * 52;
        const stroke = p.canary_breached ? "#ff3b5c" : (p.ready ? "#00e599" : "#f59e0b");
        const cls = (!p.canary_breached && p.ready) ? "pulse-line" : "";
        const label = p.canary_breached ? "QUARANTINED · 0/100" : (p.ready ? ("VERIFIED · " + p.trust_score + "/100") : ("KEY NEEDED · " + p.trust_score + "/100"));
        paths += `<path d="M 280 ${{mid}} C 345 ${{mid}}, 355 ${{y}}, 420 ${{y}}" fill="none" stroke="${{stroke}}" stroke-width="1.8" class="${{cls}}"/>`;
        paths += !p.canary_breached
          ? `<path d="M 630 ${{y}} C 685 ${{y}}, 695 ${{mid}}, 745 ${{mid}}" fill="none" stroke="${{stroke}}" stroke-width="1.6" class="${{cls}}"/>`
          : `<text x="645" y="${{y + 4}}" fill="#ff3b5c" font-family="monospace" font-size="11.5">✕ SEVERED</text>`;
        boxes += `<g transform="translate(420, ${{y - 19}})"><rect width="210" height="38" rx="9" fill="#111317" stroke="${{stroke}}" stroke-width="1.2"/><text x="11" y="16" fill="#f2f4f3" font-size="12" font-weight="500">${{esc(p.name.slice(0, 24))}}</text><text x="11" y="30" fill="${{stroke}}" font-family="monospace" font-size="10">${{label}}</text></g>`;
      }});
      stage.innerHTML = `<svg viewBox="0 0 900 ${{h}}" width="100%" height="${{h}}" role="img" aria-label="Live Routing Pulse Visualizer"><path d="M 135 ${{mid}} L 175 ${{mid}}" stroke="#00e599" stroke-width="2" class="pulse-line"/>${{paths}}<g transform="translate(10, ${{mid - 26}})"><rect width="125" height="52" rx="10" fill="#111317" stroke="rgba(255,255,255,0.14)"/><text x="12" y="22" fill="#00e599" font-family="monospace" font-size="10">PROMPT</text><text x="12" y="38" fill="#f2f4f3" font-size="12">+ Canary</text></g><g transform="translate(175, ${{mid - 28}})"><rect width="105" height="56" rx="11" fill="#15181d" stroke="#00e599"/><text x="12" y="23" fill="#00e599" font-family="monospace" font-size="10">ROUTER</text><text x="12" y="40" fill="#f2f4f3" font-size="12.5" font-weight="600">{app_name}</text></g>${{boxes}}<g transform="translate(745, ${{mid - 26}})"><rect width="140" height="52" rx="10" fill="#111317" stroke="#38bdf8"/><text x="12" y="22" fill="#38bdf8" font-family="monospace" font-size="10">SOLANA</text><text x="12" y="38" fill="#f2f4f3" font-size="12">Ed25519 Receipt</text></g></svg>`;
    }}

    async function submitGpuProvider(ev) {{
      ev.preventDefault();
      const name = document.getElementById("regName").value.trim();
      const payout_wallet = document.getElementById("regWallet").value.trim();
      const endpoint_url = document.getElementById("regEndpoint").value.trim();
      const model_slug = document.getElementById("regSlug").value.trim();
      const upstream_model_id = document.getElementById("regUpstream").value.trim();
      const price_micros_per_million = Number(document.getElementById("regPrice").value || "120000");

      const res = await fetch("/v1/providers/register", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ name, endpoint_url, payout_wallet, model_slug, upstream_model_id, price_micros_per_million, supports_zero_retention: true }})
      }});
      const data = await res.json();
      if (!res.ok) return showBanner("err", "<b>SSRF / Validation Blocked:</b> " + esc(data.error?.message || "Invalid endpoint"));
      document.getElementById("regName").value = "";
      document.getElementById("regEndpoint").value = "";
      await refreshAll();
      showBanner("ok", "<b>" + esc(name) + "</b> registered at 85/100 probationary trust.");
      setView("truth");
    }}

    async function refreshAll() {{
      const [mRes, lbRes, aRes] = await Promise.all([fetch("/v1/models"), fetch("/v1/providers/leaderboard"), fetch("/v1/audits")]);
      const mData = await mRes.json();
      const lbData = await lbRes.json();
      const aData = await aRes.json();

      cachedModels = (mData.data || []).slice().sort((a, b) => Number(b.ready) - Number(a.ready));
      cachedProviders = lbData.providers || [];
      cachedAudits = aData.audits || [];
      providerDefaultModels = {{}};

      const sel = document.getElementById("modelSelect");
      const prev = sel.value;
      sel.innerHTML = "";
      const bar = document.getElementById("modelBar");
      bar.innerHTML = "";

      cachedModels.forEach(m => {{
        if (!providerDefaultModels[m.owned_by]) providerDefaultModels[m.owned_by] = m.id;
        const o = document.createElement("option");
        o.value = m.id;
        sel.appendChild(o);
      }});
      if (prev && cachedModels.some(m => m.id === prev)) sel.value = prev;
      else if (cachedModels.length > 0) sel.value = cachedModels[0].id;

      cachedModels.forEach(m => {{
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "model-chip" + (m.id === sel.value ? " selected" : "");
        btn.setAttribute("data-id", m.id);
        btn.onclick = () => {{ selectModel(m.id); if (!m.ready) toggleKeyModal(true); }};
        btn.innerHTML = `<img src="${{iconForProvider(m.owned_by)}}" alt=""/><span>${{esc(m.id)}}</span><span style="font-family:var(--mono);font-size:11px;color:${{m.ready ? 'var(--emerald)' : 'var(--amber)'}};">${{m.ready ? m.trust_score : 'Key'}}</span>`;
        bar.appendChild(btn);
      }});

      renderVisualizer();

      const pList = document.getElementById("providersList");
      pList.innerHTML = cachedProviders.map((p, i) => {{
        const act = p.canary_breached
          ? `<button class="btn" onclick="resetDemoBoard()">Restore</button>`
          : (p.ready ? `<button class="btn btn-primary" onclick="runAudit(cachedProviders[${{i}}].provider_id,cachedProviders[${{i}}].name)">Test Honesty</button>` : `<button class="btn" onclick="toggleKeyModal(true)">Connect Key</button>`);
        return `<li class="ruled-row"><div><div style="font-weight:500;">${{esc(p.name)}}</div><div style="font-family:var(--mono);font-size:12px;color:var(--muted);">${{esc(p.provider_id)}} · Trust ${{p.trust_score}}/100</div></div><div>${{act}}</div></li>`;
      }}).join("");

      const gal = document.getElementById("auditsGallery");
      if (cachedAudits.length > 0) {{
        gal.innerHTML = cachedAudits.slice(0, 6).map((a, i) => {{
          return `<div class="receipt-item"><img src="/v1/receipts/${{encodeURIComponent(a.audit_id)}}/og.svg?t=${{a.canary_breached ? 1 : 0}}" alt="Audit receipt for ${{esc(a.provider_name)}}"/><div style="display:flex;justify-content:space-between;align-items:center;gap:8px;"><span style="font-family:var(--mono);font-size:12px;color:var(--muted);">${{esc(a.model_slug)}} · ${{a.latency_ms}} ms</span>${{!a.canary_breached ? `<button class="btn btn-danger" style="padding:5px 11px;font-size:12px;" onclick="simulateLeak(cachedAudits[${{i}}].canary_trap_path,cachedAudits[${{i}}].provider_name)">Simulate Privacy Leak</button>` : `<span style="font-family:var(--mono);font-size:12px;color:var(--crimson);">SLASHED</span>`}}</div></div>`;
        }}).join("");
      }}
    }}

    (async function boot() {{
      const initialHash = (location.hash || "").replace("#", "");
      if (VIEW_TITLES[initialHash]) setView(initialHash);
      if (connectedWallet) {{
        document.getElementById("walletBtn").textContent = connectedWallet.slice(0, 4) + "..." + connectedWallet.slice(-4);
        document.getElementById("regWallet").value = connectedWallet;
      }}
      await ensureSessionAccount(false);
      await refreshAll();
    }})();
  </script>
</body>
</html>"##,
        app_name = xml_escape(&b.app_name),
        cluster = xml_escape(b.solana_cluster.as_str()),
        credit_token = xml_escape(&b.credit_token_symbol),
        credit_terms = xml_escape(&b.disclosures.credit_terms),
    );

    Html(html)
}
