import { ImageResponse } from "next/og";

export const size = { width: 1200, height: 630 };
export const contentType = "image/png";
export const alt = "SunRoute: one API for AI models you can check";

export default function OpengraphImage() {
  const brand = process.env.NEXT_PUBLIC_BRAND_NAME || "SunRoute";

  return new ImageResponse(
    (
      <div
        style={{
          width: "100%",
          height: "100%",
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          background: "#0b0d14",
          padding: 72,
          fontFamily: "sans-serif",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
          <svg width="32" height="32" viewBox="0 0 24 24" fill="none">
            <path d="M4.85 12.88A7.2 7.2 0 0 1 12.88 4.85M19.15 11.12A7.2 7.2 0 0 1 11.12 19.15" stroke="#eef0f5" strokeWidth="2.1" strokeLinecap="round" />
            <path d="M5.5 18.5 18.5 5.5" stroke="#00e599" strokeWidth="2.1" strokeLinecap="round" />
            <path d="M5.8 13.8 13.8 5.8M10.2 18.2 18.2 10.2" stroke="#00e599" strokeWidth="1.8" strokeLinecap="round" />
          </svg>
          <div style={{ color: "#eef0f5", fontSize: 30, letterSpacing: -0.5 }}>{brand}</div>
        </div>

        <div style={{ display: "flex", flexDirection: "column" }}>
          <div
            style={{
              color: "#eef0f5",
              fontSize: 72,
              lineHeight: 1.05,
              letterSpacing: -2.5,
              maxWidth: 940,
            }}
          >
            Call any AI model. Know the provider is honest.
          </div>
          <div style={{ color: "#a3a9b8", fontSize: 30, marginTop: 28, maxWidth: 900, lineHeight: 1.4 }}>
            We check that a provider will not keep your prompt and is running the model it advertises.
          </div>
        </div>

        <div style={{ display: "flex", gap: 40, color: "#7a8296", fontSize: 24 }}>
          <div style={{ display: "flex" }}>Privacy leak check</div>
          <div style={{ display: "flex" }}>Model authenticity check</div>
          <div style={{ display: "flex" }}>Signed receipts</div>
        </div>
      </div>
    ),
    size,
  );
}
