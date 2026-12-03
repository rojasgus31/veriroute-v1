'use client';

export default function Page() {
    return (
        <main style={{ padding: 40, fontFamily: 'sans-serif', background: '#090d16', color: '#ffffff', minHeight: '100vh', display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center' }}>
            <div style={{ maxWidth: 800, width: '100%', background: '#111827', padding: 40, borderRadius: 12, border: '1px solid #1f2937', boxShadow: '0 10px 25px -5px rgba(0, 0, 0, 0.3)' }}>
                <h1 style={{ fontSize: 32, fontWeight: 'bold', marginBottom: 12, color: '#34d399' }}>$CREDIT & TGE Dashboard</h1>
                <p style={{ fontSize: 16, color: '#9ca3af', marginBottom: 24 }}>
                    Manage your $CREDIT balance, burn tokens on Solana, and track TGE points accrual from verifiable inferences.
                </p>
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16, marginBottom: 24 }}>
                    <div style={{ background: '#1f2937', padding: 20, borderRadius: 8 }}>
                        <h3 style={{ fontSize: 18, fontWeight: '600', marginBottom: 8, color: '#60a5fa' }}>Wallet $CREDIT Balance</h3>
                        <p style={{ fontSize: 24, fontWeight: 'bold', color: '#ffffff' }}>10.00 $CREDIT</p>
                        <p style={{ fontSize: 12, color: '#9ca3af', marginTop: 4 }}>Non-transferable compute credit ($10.00 USD peg)</p>
                    </div>
                    <div style={{ background: '#1f2937', padding: 20, borderRadius: 8 }}>
                        <h3 style={{ fontSize: 18, fontWeight: '600', marginBottom: 8, color: '#f43f5e' }}>TGE Points Accrued</h3>
                        <p style={{ fontSize: 24, fontWeight: 'bold', color: '#ffffff' }}>1,450 Points</p>
                        <p style={{ fontSize: 12, color: '#9ca3af', marginTop: 4 }}>Earned via settled inferences</p>
                    </div>
                </div>
                <div>
                    <a href="/" style={{ background: '#374151', color: '#ffffff', padding: '12px 24px', borderRadius: 6, fontWeight: '600', textDecoration: 'none', display: 'inline-block' }}>
                        Back to Truth Board
                    </a>
                </div>
            </div>
        </main>
    );
}
