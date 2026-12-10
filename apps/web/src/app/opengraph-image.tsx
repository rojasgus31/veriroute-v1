import { ImageResponse } from "next/og";

export const size = { width: 1200, height: 630 };
export const contentType = "image/png";
export const alt = "SolRoute: one API for AI models you can check";

export default function OpengraphImage() {
  const brand = process.env.NEXT_PUBLIC_BRAND_NAME || "SolRoute";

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
          <div
            style={{
              width: 22,
              height: 22,
              borderRadius: 999,
              border: "3px solid #00e599",
            }}
          />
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
