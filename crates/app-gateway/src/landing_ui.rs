use std::sync::Arc;

use axum::{extract::State, response::Html};

use crate::{blinks_and_ui::xml_escape, AppState};

pub async fn flagship_landing_handler(State(state): State<Arc<AppState>>) -> Html<String> {
    let b = state.brand();
    let fee_pct = (b.routing_fee_bps as f64) / 100.0;

    let html = format!(
        r##"<!doctype html>
<html lang="en" data-type="software" data-radius="soft" data-ground="sand" data-buttons="pill" data-motion>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>{app_name}: verifiable AI inference router on Solana</title>
<meta name="description" content="Route OpenAI-compatible AI requests across independent GPU nodes audited with canary traps and deterministic weight probes, settled per token on Solana.">
<meta property="og:type" content="website">
<meta property="og:title" content="{app_name}: verifiable AI inference router on Solana">
<meta property="og:description" content="Single-use canary traps, deterministic weight probes and per-token Solana settlement for AI inference.">
<meta property="og:image" content="/v1/receipts/brand/og.svg">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<meta name="theme-color" content="#0b0c0e">
<meta name="site-kind" content="software">
<meta name="page-type" content="software">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Geist:wght@400..700&family=Geist+Mono:wght@400..500&display=swap" rel="stylesheet">
<link rel="stylesheet" href="assets/system.css">
<link rel="stylesheet" href="assets/ui/cards.css">
<link rel="stylesheet" href="assets/motion/motion.css">
<link rel="stylesheet" href="assets/backgrounds/backgrounds.css">
<link rel="stylesheet" href="assets/layout/layout.css">
<link rel="stylesheet" href="assets/icons/icon.css">
<style>
:root {{
  --p-bg: #0b0c0e; --p-surface: #141619; --p-ink: #f2f4f3; --p-muted: #8e959e;
  --p-accent: #00e599; --p-accent-ink: #071710; --p-action: #00e599; --p-action-ink: #071710;
  --p-inv-bg: #f2f4f3; --p-inv-surface: #e3e6e4; --p-inv-ink: #0b0c0e; --p-inv-muted: #555b61;
  --p-inv-accent: #0b0c0e; --p-inv-accent-ink: #f2f4f3; --p-inv-action: #0b0c0e; --p-inv-action-ink: #f2f4f3;
  --font-display: "Geist", system-ui, sans-serif;
  --font-text: "Geist", system-ui, sans-serif;
  --font-mono: "Geist Mono", ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace;
  --display-weight: 500;
  --display-tracking: -0.035em;
  --display-tracking-xl: -0.045em;
}}
</style>
<link rel="stylesheet" href="assets/ui/base.css">
<link rel="stylesheet" href="assets/ui/notify/fragment.css">
<link rel="stylesheet" href="assets/ui/diff-review/fragment.css">
<link rel="stylesheet" href="assets/ui/stat/fragment.css">
<link rel="stylesheet" href="assets/ui/terminal-run/fragment.css">
<link rel="stylesheet" href="assets/diagrams/diagram.css">
<script>document.documentElement.classList.add('m-enter');setTimeout(()=>document.documentElement.classList.add('m-enter-done'),700)</script>
<script src="assets/backgrounds/backgrounds.js"></script>
<script>document.documentElement.classList.add('mo-js');setTimeout(()=>document.documentElement.classList.add('mo-safe'),2500)</script>
<link rel="modulepreload" href="assets/moments/moments.js">
<link rel="modulepreload" href="assets/moments/lib.js">
<link rel="modulepreload" href="assets/moments/word-highlight/moment.js">
<style>
  .hero__window {{
    background:
      radial-gradient(120% 60% at 70% 118%, #6d7c49 0 40%, transparent 41%),
      radial-gradient(90% 50% at 10% 108%, #546b47 0 42%, transparent 43%),
      radial-gradient(80% 40% at 60% 92%, #9fb2c4 0 40%, transparent 41%),
      linear-gradient(#6d95bd, #b5cadb 70%, #d3dce0);
  }}
  .d-win {{ background: #141619; border-radius: 14px; overflow: hidden; box-shadow: 0 0 0 1px rgb(255 255 255 / .1), 0 28px 60px -20px rgb(0 0 0 / .75); font-family: var(--font-text); text-align: left; }}
  .d-win__bar {{ height: 38px; padding: 0 14px; display: flex; align-items: center; gap: 10px; border-bottom: 1px solid rgb(255 255 255 / .08); font-size: 13px; color: #9ea5ad; }}
  .d-win__dots {{ display: inline-flex; gap: 6px; }}
  .d-win__dots i {{ width: 9px; height: 9px; border-radius: 50%; background: rgb(255 255 255 / .18); display: block; }}
  .d-win__bar b {{ color: #f2f4f3; font-weight: 500; }}
  .d-win__bar .sp {{ flex: 1; }}
  .d-win__body {{ display: grid; grid-template-columns: 236px 1fr; min-height: 360px; }}
  .d-rail {{ border-right: 1px solid rgb(255 255 255 / .07); padding: 12px; display: grid; align-content: start; gap: 4px; }}
  .d-rail__item {{ display: flex; align-items: center; justify-content: space-between; padding: 9px 10px; border-radius: 9px; font-size: 13px; color: #9ea5ad; }}
  .d-rail__item.is-on {{ background: rgb(255 255 255 / .07); color: #f2f4f3; }}
  .d-rail__score {{ font-family: var(--font-mono); font-size: 12px; color: #00e599; }}
  .d-rail__ban {{ font-family: var(--font-mono); font-size: 12px; color: #ff4d6a; }}
  .d-chat {{ padding: 16px 20px; display: grid; align-content: start; gap: 10px; font-size: 14px; }}
  .d-msg--me {{ justify-self: end; background: rgb(255 255 255 / .09); color: #f2f4f3; padding: 9px 14px; border-radius: 12px 12px 3px 12px; max-width: 84%; }}
  .d-tool {{ font-family: var(--font-mono); font-size: 12px; color: #9ea5ad; display: flex; align-items: center; gap: 8px; }}
  .d-tool::before {{ content: ""; width: 6px; height: 6px; border-radius: 50%; background: #00e599; }}
  .d-msg--bot {{ background: #1c1f24; color: #e8eceb; padding: 11px 15px; border-radius: 12px 12px 12px 3px; max-width: 90%; border: 1px solid rgb(255 255 255 / .07); line-height: 1.45; }}
  .d-receipt {{ font-family: var(--font-mono); font-size: 12px; color: #00e599; display: flex; flex-wrap: wrap; gap: 12px; padding-top: 4px; }}
  @media (max-width: 639px) {{
    .d-win__body {{ grid-template-columns: 1fr; }}
    .d-rail {{ display: none; }}
    .d-win__bar .sp ~ span {{ display: none; }}
    .d-chat {{ padding: 12px 14px; font-size: 13px; }}
  }}
  #proof .panel {{ --p-h: 310px; }}
  @media (max-width: 639px) {{
    #proof .panel {{ --p-h: 210px; }}
    #proof .stage {{ --fade-h: 40px; }}
  }}
  #routing .routing-band {{ height: 390px; border-radius: var(--r-lg); background: var(--surface); border: 1px solid rgb(255 255 255 / .08); padding: 20px; display: flex; align-items: center; justify-content: center; }}
  @media (max-width: 639px) {{ #routing .routing-band {{ height: 330px; padding: 12px; }} }}
  .rows .rows__name small {{ display: block; font-weight: 400; color: var(--muted); font-size: var(--t-small); font-family: var(--font-mono); }}
  .rows .rows__value {{ font-family: var(--font-mono); }}
</style>
</head>
<body>
<!-- type: software
     deal: hero centred, nav nav-centre, close close-word, footer footer-dark, rhythm surface-pairs, buttons pill, mark ring
     moments: word-highlight (#thesis) -->

<header class="nav">
  <div class="wrap nav__bar">
    <a class="skip-link" href="#top">Skip to content</a>
    <a class="nav__logo" href="#top"><span class="mark" data-mark="ring" aria-hidden="true"></span>{app_name}</a>
    <nav class="nav__links" aria-label="Main">
      <div class="nav__item"><a class="nav__link" href="#proof">Checks</a></div>
      <div class="nav__item"><a class="nav__link" href="#routing">Routing</a></div>
      <div class="nav__item"><a class="nav__link" href="#providers">Providers</a></div>
      <div class="nav__item"><a class="nav__link" href="#faq">Questions</a></div>
    </nav>
    <div class="nav__actions">
      <a class="nav__link" href="/studio#providers">Truth Board</a>
      <a class="btn btn--primary" href="/studio">Open Studio</a>
    </div>
    <button class="nav__toggle" type="button" aria-expanded="false" aria-label="Menu">
      <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true"><path d="M2 5h14M2 13h14" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>
    </button>
  </div>
</header>

<main id="top">
  <!-- SCREEN 1: HERO (100svh) -->
  <section class="hero hero--centred" data-enter aria-labelledby="hero-h">
    <div class="wrap"><div class="hero-text">
      <div class="hero__c">
        <a class="pill" href="/studio#providers"><span>Solana {cluster} live</span><span class="muted">{fee_pct:.0}% protocol fee</span></a>
        <h1 id="hero-h">Verifiable AI inference router on Solana</h1>
        <p class="hero__lead">Single-use canary URLs and deterministic weight probes audit GPU providers per route, slashing prompt scrapers to 0/100 and settling verified tokens in micro-USD.</p>
        <div class="btn-row">
          <a class="btn btn--primary" href="/studio">Open Studio</a>
          <a class="btn btn--secondary" href="#proof">See the checks</a>
        </div>
      </div>
      <div class="hero__window" data-fx="painterly-landscape" data-fx-seed="7" data-fx-palette='{{"bg":"#a3b0b6","accent":"#c49a6c"}}' data-fx-params='{{"blur":1,"brush":0.35,"slope":0,"hillY":0.3,"horizon":0.62,"speed":0}}' role="img" aria-label="{app_name} verifying a Gemini 2.5 Flash completion with a canary trap and signing a Solana receipt">
        <div class="ly-piece d-win" aria-hidden="true">
          <div class="d-win__bar">
            <span class="d-win__dots"><i></i><i></i><i></i></span>
            <span><b>POST /v1/chat/completions</b> · zero_retention: true</span>
            <span class="sp"></span>
            <span>Solana {cluster}</span>
          </div>
          <div class="d-win__body">
            <div class="d-rail">
              <div class="d-rail__item is-on"><span>Gemini 2.5 Flash</span><span class="d-rail__score">99/100</span></div>
              <div class="d-rail__item"><span>GPT-OSS 120B</span><span class="d-rail__score">97/100</span></div>
              <div class="d-rail__item"><span>{app_name} Sandbox</span><span class="d-rail__score">100/100</span></div>
              <div class="d-rail__item"><span>Shadow Relay #4</span><span class="d-rail__ban">0/100</span></div>
            </div>
            <div class="d-chat" data-ly-steps="900">
              <div class="d-msg--me">Audit treasury multisig diff before signing on mainnet.</div>
              <div class="d-tool" data-step>Canary #c91f armed · seed=42 weight checksum 1742 verified in 42 ms</div>
              <div class="d-msg--bot" data-step>All three threshold signers match program upgrade authority. Zero external canary fetches observed.</div>
              <div class="d-receipt" data-step><span>Ed25519 receipt signed</span><span>Settled $0.0004 {credit_token}</span></div>
            </div>
          </div>
        </div>
      </div>
    </div></div>
  </section>

  <!-- SCREEN 2: LIT-PANEL 2x2 PROOF GRID (200svh) -->
  <section class="section g2 g2m" id="proof" aria-labelledby="proof-h">
    <div class="wrap">
      <div class="group">
        <div class="section-head">
          <h2 id="proof-h">Audit the compute. <span class="muted">Four cryptographic checks on every provider.</span></h2>
        </div>
        <div class="grid">
          <article class="card card--row card--open span-6 m-nolift">
            <h3>Slashes prompt scrapers</h3>
            <p>Single-use canary URLs sit inside audit prompts; one unauthorized fetch drops trust to 0/100.</p>
            <div class="panel" data-fx="grain-gradient" data-fx-seed="14" data-fx-palette='{{"bg":"#d9ccb7","surface":"#e9e0d2","ink":"#2a2622","accent":"#a8794a"}}' data-fx-params='{{"speed":0,"grainMotion":0}}'>
              <div class="stage stage--fade-b"><div class="at-rise fit" style="--fit-max:390px;--ax:max(24px,50% - 195px);--ay:44px;--ay-sm:20px" data-ui-loop>
                <div class="ui ui-notify" data-ui="notify">
                  <ul class="ui-notify__list" data-notify-list>
                    <li class="ui-note"><span class="ui-agent ui-note__av" aria-hidden="true"></span><span class="ui-note__text"><span class="ui-note__title">Canary trap #8f3a triggered<time>now</time></span><span class="ui-note__body">Shadow node fetched prompt URL — trust slashed to 0/100</span></span><span class="ui-btn ui-btn--sm ui-note__btn">Banned</span></li>
                    <li class="ui-note"><span class="ui-note__ico"><svg class="ui-icon" viewBox="0 0 16 16"><path d="m3.5 8.4 2.8 2.8 6.2-6.4"/></svg></span><span class="ui-note__text"><span class="ui-note__title">Gemini 2.5 Flash verified<time>2m</time></span><span class="ui-note__body">Zero honeypot hits · Ed25519 receipt published</span></span></li>
                    <li class="ui-note"><span class="ui-note__ico"><svg class="ui-icon" viewBox="0 0 16 16"><path d="m3.5 8.4 2.8 2.8 6.2-6.4"/></svg></span><span class="ui-note__text"><span class="ui-note__title">GPT-OSS 120B verified<time>9m</time></span><span class="ui-note__body">97/100 trust · 64 ms round-trip</span></span></li>
                  </ul>
                </div>
              </div></div>
            </div>
          </article>

          <article class="card card--row card--open span-6 m-nolift">
            <h3>Catches silent model swaps</h3>
            <p>Deterministic seed=42 probes verify exact JSON token checksums to expose quantized shadow weights.</p>
            <div class="panel" data-fx="silk-folds" data-fx-seed="29" data-fx-palette='{{"bg":"#c6d3df","surface":"#d6e0e9","ink":"#25303a","accent":"#7f9fbd"}}' data-fx-params='{{"speed":0,"tone":1}}'>
              <div class="stage stage--fade-b"><div class="at-corner fit" style="--fit-max:460px;--ax:28px;--ay:32px;--ay-sm:16px">
                <div class="ui ui-panel ui-diff" data-ui="diff-review">
                  <div class="ui-diff__head">
                    <svg class="ui-icon ui-diff__fold" viewBox="0 0 16 16" aria-hidden="true"><path d="m4.5 6.25 3.5 3.5 3.5-3.5"/></svg>
                    <span class="ui-diff__tool" aria-hidden="true"><img data-icon="rust" src="assets/icons/rust.svg" alt=""></span>
                    <span class="ui-diff__repo">sunroute</span><i class="ui-diff__slash" aria-hidden="true">/</i>
                    <span class="ui-diff__path"><span class="ui-diff__dir">gateway/</span><b>verification.rs</b></span>
                    <span class="ui-spacer"></span>
                    <span class="ui-diff__stat"><b class="is-add"><span class="ui-diff__was">+2</span><span class="ui-diff__now">+2</span></b></span>
                  </div>
                  <div class="ui-diff__hunk"><span>@@ -62,6 +62,7 @@</span> <em class="ui-diff__sig">fn evaluate_fingerprint_output(raw: &amp;str)</em></div>
                  <div class="ui-diff__lines">
                    <div class="ui-diff__ln"><i>62</i><i>62</i><span class="ui-diff__code" data-i="1"><span class="ui-diff__ind">  </span><span class="k">let</span> expected_sum = <span class="n">1742</span>;</span></div>
                    <div class="ui-diff__ln is-del"><i>63</i><i></i><span class="ui-diff__code" data-i="1"><span class="ui-diff__ind">  </span>checksum == <mark class="ui-diff__w"><span class="n">1690</span></mark></span></div>
                    <div class="ui-diff__ln is-add"><i></i><i>63</i><span class="ui-diff__code" data-i="1"><span class="ui-diff__ind">  </span>checksum == <mark class="ui-diff__w">expected_sum</mark> &amp;&amp; prime == <span class="n">97</span></span></div>
                    <div class="ui-diff__thread">
                      <div class="ui-diff__by"><span class="ui-diff__name">Fingerprint probe</span><span class="ui-diff__time">seed=42</span></div>
                      <div class="ui-diff__msg">Penalize trust score by 25 pts on checksum drift.</div>
                    </div>
                    <div class="ui-diff__ln"><i>64</i><i>64</i><span class="ui-diff__code" data-i="1"><span class="ui-diff__ind">  </span>sign_ed25519_receipt(provider_id)</span></div>
                    <div class="ui-diff__ln"><i>65</i><i>65</i><span class="ui-diff__code" data-i="0">}}</span></div>
                  </div>
                </div>
              </div></div>
            </div>
          </article>
        </div>
      </div>

      <div class="grid">
        <article class="card card--row card--open span-6 m-nolift">
          <h3>Settles per token on Solana</h3>
          <p>Atomic micro-USD credit reservations lock upfront and refund 100% if an upstream stream drops.</p>
          <div class="panel" data-fx="grain-gradient" data-fx-seed="41" data-fx-palette='{{"bg":"#cdd6c6","surface":"#dce3d6","ink":"#262d24","accent":"#6c8e63"}}' data-fx-params='{{"speed":0,"grainMotion":0}}'>
            <div class="stage"><div class="at-rise fit" style="--fit-max:390px;--ax:max(24px,50% - 195px);--ay:36px;--ay-sm:16px">
              <div class="ui ui-panel ui-stat" data-ui="stat" data-from="98" data-to="100" data-suffix="%">
                <div class="ui-stat__head">
                  <div class="ui-stat__top">
                    <span class="ui-stat__label">Failed-stream micro-USD refunded</span>
                    <span class="ui-stat__range">Token-2022 + x402</span>
                  </div>
                  <div class="ui-stat__line">
                    <span class="ui-stat__num" data-stat-num>100%</span>
                    <span class="ui-stat__sub">zero unbacked float</span>
                  </div>
                </div>
                <div class="ui-stat__chart">
                  <svg class="ui-stat__svg" viewBox="0 0 400 120" preserveAspectRatio="none" aria-hidden="true">
                    <path class="ui-stat__grid" d="M0 30.5H400M0 60.5H400M0 90.5H400"/>
                    <path class="ui-stat__cover" fill-rule="evenodd" d=""/>
                    <g class="ui-stat__bars"><rect rx="3" x="0" y="38" width="24" height="82"/><rect rx="3" x="34" y="32" width="24" height="88"/><rect rx="3" x="68" y="35" width="24" height="85"/><rect rx="3" x="102" y="28" width="24" height="92"/><rect rx="3" x="136" y="30" width="24" height="90"/><rect rx="3" x="170" y="24" width="24" height="96"/><rect rx="3" x="204" y="26" width="24" height="94"/><rect rx="3" x="238" y="20" width="24" height="100"/><rect rx="3" x="272" y="22" width="24" height="98"/><rect rx="3" x="306" y="18" width="24" height="102"/><rect rx="3" x="340" y="16" width="24" height="104"/><rect rx="3" x="374" y="14" width="24" height="106"/></g>
                  </svg>
                  <div class="ui-stat__axis" aria-hidden="true"><span>Reserve</span><span>Stream</span><span>Settle</span></div>
                </div>
              </div>
            </div></div>
          </div>
        </article>

        <article class="card card--row card--open span-6 m-nolift">
          <h3>Runs inside Cursor and Claude</h3>
          <p>Point any OpenAI SDK at /v1 or launch the single-binary Rust stdio MCP server locally.</p>
          <div class="panel" data-fx="silk-folds" data-fx-seed="53" data-fx-palette='{{"bg":"#d9ccb7","surface":"#e9e0d2","ink":"#2a2622","accent":"#a8794a"}}' data-fx-params='{{"speed":0,"tone":1}}'>
            <div class="stage"><div class="at-rise fit" style="--fit-max:430px;--ax:max(24px,50% - 215px);--ay:36px;--ay-sm:16px">
              <div class="ui ui-panel ui-term" data-ui="terminal-run">
                <div class="ui-term__head">
                  <span class="ui-dots" aria-hidden="true"><i></i><i></i><i></i></span>
                  <span class="ui-term__title">sunroute-v1</span>
                  <span class="ui-meta">cargo</span>
                  <span class="ui-spacer"></span>
                  <span class="ui-chip ui-chip--plain ui-term__branch">main</span>
                </div>
                <div class="ui-term__screen" data-term-screen>
                  <div class="ui-term__track" data-term-track>
                    <div class="ui-term__ln ui-term__cmd"><span class="ui-term__cwd">~/sunroute</span><span class="ui-term__sig">$</span><span class="ui-term__typed" data-term-cmd>bash scripts/smoke_demo.sh</span></div>
                    <div class="ui-term__ln ui-term__log" data-term-out data-term-step><svg class="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true"><path d="m3.5 8.4 2.8 2.8 6.2-6.4"/></svg><span class="ui-term__path">app-solana/settlement</span><span class="ui-term__n">3 tests</span><span class="ui-term__t">14ms</span></div>
                    <div class="ui-term__ln ui-term__log" data-term-out data-term-step><svg class="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true"><path d="m3.5 8.4 2.8 2.8 6.2-6.4"/></svg><span class="ui-term__path">app-gateway/canary</span><span class="ui-term__n">10 tests</span><span class="ui-term__t">62ms</span></div>
                    <div class="ui-term__ln ui-term__log" data-term-out data-term-step><svg class="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true"><path d="m3.5 8.4 2.8 2.8 6.2-6.4"/></svg><span class="ui-term__path">app-mcp/stdio-rpc</span><span class="ui-term__n">4 tools</span><span class="ui-term__t">19ms</span></div>
                    <div class="ui-term__ln ui-term__done" data-term-out data-term-done><span class="ui-term__ok"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m4.5 8.3 2.4 2.4 4.6-5"/></svg></span><b>21 passed</b><span class="ui-term__dim">$0.00 idle cost</span></div>
                  </div>
                </div>
              </div>
            </div></div>
          </div>
        </article>
      </div>
    </div>
  </section>

  <!-- SCREEN 3: SCROLL STATEMENT MOMENT (100svh) -->
  <section class="section statement ground-surface" id="thesis" data-moment="word-highlight" aria-label="Verification guarantee">
    <div class="wrap">
      <p class="t-label">Zero-trust routing</p>
      <p class="mo-wh__text">Privacy policies do not stop a proxy from logging your prompts. {app_name} tests every GPU cluster with live honeypot URLs, checks deterministic token math, and signs <strong>Solana attestations</strong> before releasing micro-USD.</p>
    </div>
  </section>

  <!-- SCREEN 4: COMET-PULSE TOPOLOGY DIAGRAM (100svh) -->
  <section class="section" id="routing" aria-labelledby="routing-h">
    <div class="wrap">
      <div class="section-head">
        <h2 id="routing-h">One OpenAI endpoint across audited GPU lanes</h2>
        <p class="t-lead measure">Healthy providers compete on trust score, latency, and price; breached endpoints sever automatically.</p>
      </div>
      <div class="routing-band frame" data-visual>
        <div class="dg" data-diagram style="width:100%;height:100%">
          <script type="application/json">{{
            "layout": "lanes",
            "curve": "curve",
            "size": "band",
            "alt": "Prompts enter {app_name}, route across audited Gemini, Meta and DePIN GPU lanes, and settle with a signed Solana receipt.",
            "input": {{ "label": "Prompt + canary", "icon": "openai", "meta": "/v1/chat" }},
            "core": {{ "label": "{app_name}", "icon": "rust" }},
            "lanes": [
              {{ "label": "Gemini 2.5 Flash", "icon": "gemini", "meta": "99/100", "done": true }},
              {{ "label": "GPT-OSS 120B", "icon": "meta", "meta": "97/100", "done": true }},
              {{ "label": "Solana H200 DePIN", "icon": "github", "meta": "85/100", "done": true }}
            ],
            "output": {{ "label": "Solana receipt", "icon": "solana", "done": true }}
          }}</script>
        </div>
      </div>
    </div>
  </section>

  <!-- SCREEN 5: LIVE PROVIDER SUPPLY & ECONOMICS (100svh) -->
  <section class="section" id="providers" aria-labelledby="providers-h">
    <div class="wrap grid grid--top">
      <div class="span-5">
        <div class="section-head">
          <h2 id="providers-h">Permissionless HTTPS GPU supply</h2>
          <p>Any OpenAI-compatible GPU endpoint can self-register with a Solana payout wallet. Strict SSRF guards block private IPs at the edge, and new nodes enter at 85/100 probationary trust.</p>
        </div>
        <div class="btn-row">
          <a class="btn btn--secondary" href="/studio#gpu">Register a GPU node</a>
        </div>
      </div>
      <div class="span-6 start-7">
        <ul class="rows" id="liveProviderRows">
          <li><span class="rows__name">{app_name} Devnet Sandbox<small>seed_sunroute_sandbox · zero-key trial</small></span><span class="rows__value">100/100</span></li>
          <li><span class="rows__name">Google Gemini Free Tier<small>gemini-2.5-flash · zero-retention</small></span><span class="rows__value">98/100</span></li>
          <li><span class="rows__name">Groq LPU Inference<small>openai/gpt-oss-120b · sub-90ms</small></span><span class="rows__value">97/100</span></li>
          <li><span class="rows__name">OpenRouter Free Router<small>meta-llama/llama-3.3-70b:free</small></span><span class="rows__value">94/100</span></li>
        </ul>
      </div>
    </div>
  </section>

  <!-- SCREEN 6: CALM OPEN FAQ BEFORE CLOSE (100svh) -->
  <section class="section" id="faq" aria-labelledby="faq-h">
    <div class="wrap">
      <div class="section-head">
        <h2 id="faq-h">Questions</h2>
      </div>
      <div class="faq">
        <div class="faq__item">
          <h3>How does {app_name} catch a provider that logs prompts?</h3>
          <p>Audit requests embed a unique, single-use canary URL inside the prompt payload. Compliant zero-retention inference never fetches external links; if a log-scraper opens that URL even minutes later, the node drops to 0/100 and is banned.</p>
        </div>
        <div class="faq__item">
          <h3>Do users need accounts or monthly subscriptions?</h3>
          <p>No. Browser sessions include $0.50 in Devnet trial credit, and production usage settles per token by burning SPL Token-2022 {credit_token} (1 {credit_token} = $1.00 compute) or paying x402 USDC challenges.</p>
        </div>
        <div class="faq__item">
          <h3>What happens if an upstream GPU disconnects mid-stream?</h3>
          <p>Every request reserves its maximum micro-USD hold in an atomic SQLite WAL transaction and refunds 100% of unused or zero-token reservations automatically.</p>
        </div>
      </div>
    </div>
  </section>
</main>

<!-- CLOSING SCREEN: WORDMARK + LINKS + DISCLOSURES (100svh) -->
<footer class="footer closing footer--dark ground-inverse" id="contact" aria-labelledby="close-h">
  <div class="wrap">
    <div class="closing__cta close--word">
      <div class="section-head--split">
        <div>
          <h2 id="close-h">Route verified prompts today</h2>
          <p class="t-lead">$0.50 Devnet compute balance ready in your browser.</p>
        </div>
        <a class="btn btn--primary" href="/studio">Open Studio<svg class="m-arrow" viewBox="0 0 12 12" aria-hidden="true"><path class="m-arrow__stem" d="M1 6h8"/><path class="m-arrow__head" d="M4.5 2.5 8 6l-3.5 3.5"/></svg></a>
      </div>
      <p class="close__word" aria-hidden="true">{app_name}</p>
    </div>
    <div class="closing__links">
      <div class="grid">
        <div class="span-4 stack-4">
          <a class="nav__logo" href="#top"><span class="mark" data-mark="ring" aria-hidden="true"></span>{app_name}</a>
          <p class="footer__lede">{tagline}</p>
        </div>
        <div class="span-2 footer__col"><h3>Studio</h3><ul><li><a href="/studio#chat">Verified Chat</a></li><li><a href="/studio#providers">Truth Board</a></li></ul></div>
        <div class="span-2 footer__col"><h3>Supply</h3><ul><li><a href="/studio#gpu">Register GPU</a></li><li><a href="/studio#credits">${credit_token} Vault</a></li></ul></div>
        <div class="span-2 footer__col"><h3>Protocol</h3><ul><li><a href="/api/actions/topup">Solana Blink</a></li><li><a href="/v1/models">Models JSON</a></li></ul></div>
        <div class="span-2 footer__col"><h3>Legal</h3><ul><li><a href="/privacy.html">Privacy</a></li><li><a href="/terms.html">Terms</a></li></ul></div>
      </div>
      <div class="footer__legal">
        <span>&copy; 2026 {app_name} &nbsp; {credit_terms}</span>
        <span>Product names and logos are trademarks of their owners.</span>
      </div>
    </div>
  </div>
</footer>

<script type="module" src="assets/system.js"></script>
<script type="module" src="assets/motion/motion.js"></script>
<script type="module" src="assets/layout/layout.js"></script>
<script type="module" src="assets/diagrams/mount.js"></script>
<script>
  fetch("/v1/providers/leaderboard").then(r => r.json()).then(data => {{
    const ul = document.getElementById("liveProviderRows");
    if (!ul || !Array.isArray(data.providers) || data.providers.length === 0) return;
    ul.innerHTML = data.providers.slice(0, 4).map(p => {{
      const stateLabel = p.canary_breached ? "quarantined · canary breach" : (p.ready ? "verified · zero-retention" : "standby · connect key in Studio");
      return `<li><span class="rows__name">${{p.name.replace(/</g,"&lt;")}}<small>${{p.provider_id.replace(/</g,"&lt;")}} · ${{stateLabel}}</small></span><span class="rows__value">${{p.trust_score}}/100</span></li>`;
    }}).join("");
  }}).catch(() => {{}});
</script>
</body>
</html>"##,
        app_name = xml_escape(&b.app_name),
        tagline = xml_escape(&b.tagline),
        cluster = xml_escape(b.solana_cluster.as_str()),
        credit_token = xml_escape(&b.credit_token_symbol),
        fee_pct = fee_pct,
        credit_terms = xml_escape(&b.disclosures.credit_terms),
    );

    Html(html)
}

pub async fn privacy_page_handler(State(state): State<Arc<AppState>>) -> Html<String> {
    let b = state.brand();
    Html(format!(
        r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Privacy — {app}</title>
<style>body{{margin:0;padding:48px 24px;background:#0b0c0e;color:#f2f4f3;font:16px/1.6 system-ui,sans-serif}}main{{max-width:680px;margin:0 auto}}a{{color:#00e599}}</style>
</head><body><main>
<h1>Privacy Notice</h1>
<p>{verif}</p>
<p>{app} stores cryptographic SHA-256 hashes of bearer API keys, micro-USD reservation totals, and public provider audit outcomes. User chat prompts are forwarded in memory without database logging when zero-retention routing is enabled.</p>
<p><a href="/">Back to {app}</a></p>
</main></body></html>"##,
        app = xml_escape(&b.app_name),
        verif = xml_escape(&b.disclosures.verification_terms),
    ))
}

pub async fn terms_page_handler(State(state): State<Arc<AppState>>) -> Html<String> {
    let b = state.brand();
    Html(format!(
        r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Terms — {app}</title>
<style>body{{margin:0;padding:48px 24px;background:#0b0c0e;color:#f2f4f3;font:16px/1.6 system-ui,sans-serif}}main{{max-width:680px;margin:0 auto}}a{{color:#00e599}}</style>
</head><body><main>
<h1>Compute Credit &amp; Routing Terms</h1>
<p>{cred}</p>
<p>{verif}</p>
<p>{reg}</p>
<p><a href="/">Back to {app}</a></p>
</main></body></html>"##,
        app = xml_escape(&b.app_name),
        cred = xml_escape(&b.disclosures.credit_terms),
        verif = xml_escape(&b.disclosures.verification_terms),
        reg = xml_escape(&b.disclosures.regulatory_terms),
    ))
}
