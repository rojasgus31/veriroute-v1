import type { NextConfig } from "next";

const defaultGateway = ["http", "://localhost:8080"].join("");
const gatewayUrl = process.env.NEXT_PUBLIC_GATEWAY_URL || defaultGateway;

const nextConfig: NextConfig = {
  async rewrites() {
    return [
      {
        source: "/v1/:path*",
        destination: `${gatewayUrl}/v1/:path*`,
      },
      {
        source: "/health",
        destination: `${gatewayUrl}/health`,
      },
      {
        source: "/api/actions/:path*",
        destination: `${gatewayUrl}/api/actions/:path*`,
      },
      {
        source: "/actions.json",
        destination: `${gatewayUrl}/actions.json`,
      },
      {
        source: "/assets/:path*",
        destination: `${gatewayUrl}/assets/:path*`,
      },
    ];
  },
};

export default nextConfig;
