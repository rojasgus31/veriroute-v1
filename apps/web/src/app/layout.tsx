import type { Metadata, Viewport } from "next";
import "./globals.css";
import { faqs } from "@/components/landing/data";

const brandName = process.env.NEXT_PUBLIC_BRAND_NAME || "SunRoute";
const siteUrl = process.env.NEXT_PUBLIC_SITE_URL || ["https", "://sunroute.xyz"].join("");

const title = `${brandName} — one API for AI models you can check`;
const description =
  "Call any AI model through one endpoint. Before a provider answers, we check that it will not keep your prompt and that it is running the model it advertises, and sign a receipt for each check.";

export const metadata: Metadata = {
  metadataBase: new URL(siteUrl),
  title: {
    default: title,
    template: `%s — ${brandName}`,
  },
  description,
  applicationName: brandName,
  keywords: [
    "AI API",
    "OpenAI compatible API",
    "AI model router",
    "prompt privacy",
    "AI provider trust",
    "verified AI inference",
    "Solana",
  ],
  alternates: { canonical: "/" },
  openGraph: {
    type: "website",
    url: "/",
    siteName: brandName,
    title,
    description,
    // og:image comes from app/opengraph-image.tsx via the file convention.
  },
  twitter: {
    card: "summary_large_image",
    title,
    description,
  },
  icons: {
    icon: [{ url: "/favicon.svg", type: "image/svg+xml" }],
  },
  robots: {
    index: true,
    follow: true,
    googleBot: { index: true, follow: true, "max-image-preview": "large", "max-snippet": -1 },
  },
};

export const viewport: Viewport = {
  themeColor: "#0b0d14",
  colorScheme: "dark",
};

const structuredData = {
  "@context": "https://schema.org",
  "@graph": [
    {
      "@type": "SoftwareApplication",
      name: brandName,
      url: siteUrl,
      applicationCategory: "DeveloperApplication",
      operatingSystem: "Any",
      description,
    },
    {
      "@type": "FAQPage",
      mainEntity: faqs.map((f) => ({
        "@type": "Question",
        name: f.q,
        acceptedAnswer: { "@type": "Answer", text: f.a },
      })),
    },
  ],
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" className="dark" suppressHydrationWarning>
      <head>
        {/* The entrance only hides things once script is running. */}
        <script dangerouslySetInnerHTML={{ __html: "document.documentElement.classList.add('m-enter')" }} />
      </head>
      <body>
        {children}
        <script
          type="application/ld+json"
          // Built from the same copy the page renders, so the two cannot drift.
          dangerouslySetInnerHTML={{ __html: JSON.stringify(structuredData) }}
        />
      </body>
    </html>
  );
}
