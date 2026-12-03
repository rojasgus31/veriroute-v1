import { ImageResponse } from 'next/og';

export async function GET(req: Request, props: { params: Promise<{ providerId: string }> }) {
    const params = await props.params;
    const providerId = params.providerId;
    return new ImageResponse(
        // @ts-ignore
        <div style={{
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'center',
            alignItems: 'center',
            background: 'linear-gradient(to bottom, #090d16, #111827)',
            width: '100%',
            height: '100%',
            color: 'white',
            fontFamily: 'sans-serif'
        }}>
            <h1 style={{ fontSize: 60, fontWeight: 'bold' }}>VeriRoute Audit Receipt</h1>
            <p style={{ fontSize: 30, color: '#10b981' }}>Provider ID: {providerId}</p>
            <p style={{ fontSize: 20, color: '#9ca3af' }}>Zero-Retention Canary & Fingerprint Verified</p>
        </div>,
        { width: 1200, height: 630 }
    );
}
