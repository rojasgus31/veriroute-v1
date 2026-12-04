import type { Metadata } from "next";

interface ReceiptPageProps {
  params: Promise<{ id: string }>;
}

export async function generateMetadata({
  params,
}: ReceiptPageProps): Promise<Metadata> {
  const { id } = await params;
  const ogSvgPath = `/v1/receipts/${encodeURIComponent(id)}/og.svg`;

  return {
    title: `Solana Audit Attestation ${id} — VeriRoute`,
    description:
      "Cryptographically signed zero-retention canary and deterministic model fingerprint audit receipt on Solana.",
    openGraph: {
      title: `Provider Verification Receipt (${id})`,
      images: [{ url: ogSvgPath, width: 1200, height: 630 }],
    },
    twitter: {
      card: "summary_large_image",
      title: `Provider Verification Receipt (${id})`,
      images: [ogSvgPath],
    },
  };
}

export default async function ReceiptPage({ params }: ReceiptPageProps) {
  const { id } = await params;
  const svgSrc = `/v1/receipts/${encodeURIComponent(id)}/og.svg`;

  return (
    <main style={{ maxWidth: 960, margin: "0 auto", padding: "40px 20px" }}>
      <a href="/">← Back to Shadow API Truth Board</a>
      <h1 style={{ fontSize: 22, marginTop: 16 }}>
        Signed Solana Audit Receipt: <code>{id}</code>
      </h1>
      <div
        style={{
          marginTop: 20,
          borderRadius: 16,
          overflow: "hidden",
          border: "1px solid var(--border)",
        }}
      >
        <img
          src={svgSrc}
          alt={`Audit Receipt ${id}`}
          style={{ width: "100%", height: "auto", display: "block" }}
        />
      </div>
    </main>
  );
}
