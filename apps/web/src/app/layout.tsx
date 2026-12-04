import type { Metadata } from "next";
import "./globals.css";

const brandName = process.env.NEXT_PUBLIC_BRAND_NAME || "VeriRoute";

export const metadata: Metadata = {
  title: `${brandName} — Shadow API Truth Board`,
  description:
    "Open Verifiable AI Inference Marketplace on Solana: Zero-retention canary traps, deterministic model fingerprinting, and x402 / SPL Token-2022 compute settlement.",
};

export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en" className="dark">
      <body>{children}</body>
    </html>
  );
}
