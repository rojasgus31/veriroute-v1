'use client';

export default function Page() {
    return (
        <main style={{ padding: 40, fontFamily: 'sans-serif', background: '#090d16', color: '#ffffff', minHeight: '100vh', display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center' }}>
            <div style={{ maxWidth: 800, width: '100%', background: '#111827', padding: 40, borderRadius: 12, border: '1px solid #1f2937', boxShadow: '0 10px 25px -5px rgba(0, 0, 0, 0.3)' }}>
                <h1 style={{ fontSize: 32, fontWeight: 'bold', marginBottom: 12, color: '#34d399' }}>VeriRoute Shadow API Truth Board</h1>
                <p style={{ fontSize: 16, color: '#9ca3af', marginBottom: 24 }}>
                    Verifiable AI Inference Marketplace on Solana ($0 Cost Until Mainnet). Zero-retention canary verification, atomic micro-USD $CREDIT settlement, and Solana Blinks.
                </p>
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16, marginBottom: 24 }}>
                    <div style={{ background: '#1f2937', padding: 20, borderRadius: 8 }}>
                        <h3 style={{ fontSize: 18, fontWeight: '600', marginBottom: 8, color: '#60a5fa' }}>Active Providers</h3>
                        <p style={{ fontSize: 24, fontWeight: 'bold', color: '#ffffff' }}>2 / 2 Verified</p>
                        <p style={{ fontSize: 12, color: '#9ca3af', marginTop: 4 }}>OpenRouter Free & Groq Free Tier</p>
                    </div>
                    <div style={{ background: '#1f2937', padding: 20, borderRadius: 8 }}>
                        <h3 style={{ fontSize: 18, fontWeight: '600', marginBottom: 8, color: '#f43f5e' }}>Canary Breaches</h3>
                        <p style={{ fontSize: 24, fontWeight: 'bold', color: '#ffffff' }}>0 Detected</p>
                        <p style={{ fontSize: 12, color: '#9ca3af', marginTop: 4 }}>100% Zero-Retention Audit Score</p>
                    </div>
                </div>
                <div style={{ display: 'flex', gap: 12 }}>
                    <a href="/dashboard" style={{ background: '#10b981', color: '#000000', padding: '10px 20px', borderRadius: 6, fontWeight: '600', textDecoration: 'none' }}>
                        Open Dashboard
                    </a>
                    <a href="/providers/new" style={{ background: '#374151', color: '#ffffff', padding: '10px 20px', borderRadius: 6, fontWeight: '600', textDecoration: 'none' }}>
                        Onboard GPU
                    </a>
                </div>
            </div>
        </main>
    );
}
