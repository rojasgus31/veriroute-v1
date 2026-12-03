'use client';

export default function Page() {
    return (
        <main style={{ padding: 40, fontFamily: 'sans-serif', background: '#090d16', color: '#ffffff', minHeight: '100vh', display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center' }}>
            <div style={{ maxWidth: 800, width: '100%', background: '#111827', padding: 40, borderRadius: 12, border: '1px solid #1f2937', boxShadow: '0 10px 25px -5px rgba(0, 0, 0, 0.3)' }}>
                <h1 style={{ fontSize: 32, fontWeight: 'bold', marginBottom: 12, color: '#34d399' }}>Onboard GPU Provider</h1>
                <p style={{ fontSize: 16, color: '#9ca3af', marginBottom: 24 }}>
                    Register your external GPU endpoint with SSRF validation, zero-retention canary integration, and Solana attestation monitoring.
                </p>
                <form onSubmit={(e) => { e.preventDefault(); alert('Provider registration submitted successfully!'); }} style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
                    <div>
                        <label style={{ display: 'block', fontSize: 14, fontWeight: '600', marginBottom: 6, color: '#d1d5db' }}>Provider Name</label>
                        <input type="text" placeholder="e.g. My Secure GPU Node" style={{ width: '100%', padding: 12, borderRadius: 6, background: '#1f2937', border: '1px solid #374151', color: '#fff', fontSize: 14 }} required />
                    </div>
                    <div>
                        <label style={{ display: 'block', fontSize: 14, fontWeight: '600', marginBottom: 6, color: '#d1d5db' }}>Endpoint URL (HTTPS Required)</label>
                        <input type="url" placeholder="https://api.mygpuprovider.com/v1" style={{ width: '100%', padding: 12, borderRadius: 6, background: '#1f2937', border: '1px solid #374151', color: '#fff', fontSize: 14 }} required />
                    </div>
                    <div>
                        <label style={{ display: 'block', fontSize: 14, fontWeight: '600', marginBottom: 6, color: '#d1d5db' }}>Model Slug</label>
                        <input type="text" placeholder="meta-llama/llama-3-70b-instruct" style={{ width: '100%', padding: 12, borderRadius: 6, background: '#1f2937', border: '1px solid #374151', color: '#fff', fontSize: 14 }} required />
                    </div>
                    <div style={{ display: 'flex', gap: 12, marginTop: 8 }}>
                        <button type="submit" style={{ background: '#10b981', color: '#000000', padding: '12px 24px', borderRadius: 6, fontWeight: '600', border: 'none', cursor: 'pointer' }}>
                            Register & Run Canary Test
                        </button>
                        <a href="/" style={{ background: '#374151', color: '#ffffff', padding: '12px 24px', borderRadius: 6, fontWeight: '600', textDecoration: 'none', display: 'inline-flex', alignItems: 'center' }}>
                            Back to Truth Board
                        </a>
                    </div>
                </form>
            </div>
        </main>
    );
}
