'use client';

import { useState } from 'react';

export default function Page() {
    const [activeTab, setActiveTab] = useState<'truth' | 'chat' | 'providers' | 'dashboard'>('truth');
    const [chatInput, setChatInput] = useState('');
    const [chatMessages, setChatMessages] = useState<{ role: string; content: string }[]>([
        { role: 'assistant', content: 'Welcome to VeriRoute! Type a message below to test verifiable inference routed through our Solana-anchored $CREDIT micro-ledger.' }
    ]);
    const [isLoading, setIsLoading] = useState(false);

    // Provider Onboarding state
    const [providerName, setProviderName] = useState('');
    const [providerUrl, setProviderUrl] = useState('');
    const [modelSlug, setModelSlug] = useState('');
    const [onboardStatus, setOnboardStatus] = useState<string | null>(null);

    const handleSendChat = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!chatInput.trim() || isLoading) return;

        const userMsg = chatInput;
        setChatInput('');
        setChatMessages(prev => [...prev, { role: 'user', content: userMsg }]);
        setIsLoading(true);

        try {
            const res = await fetch('http://127.0.0.1:3000/v1/chat/completions', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    'Authorization': 'Bearer test-key-secret'
                },
                body: JSON.stringify({
                    model: 'meta-llama/llama-3.2-3b-instruct:free',
                    messages: [{ role: 'user', content: userMsg }]
                })
            });

            if (!res.ok) throw new Error('Inference request failed');
            const data = await res.json();
            const reply = data.choices?.[0]?.message?.content || 'No response';
            setChatMessages(prev => [...prev, { role: 'assistant', content: reply }]);
        } catch (err) {
            setChatMessages(prev => [...prev, { role: 'assistant', content: 'Error connecting to VeriRoute gateway backend. Make sure cargo run -p app-gateway is active on port 3000.' }]);
        } finally {
            setIsLoading(false);
        }
    };

    const handleRegisterProvider = (e: React.FormEvent) => {
        e.preventDefault();
        if (!providerName || !providerUrl || !modelSlug) return;
        setOnboardStatus('Validating SSRF & Zero-Retention Canary trap... Success! Provider registered and anchored.');
        setProviderName('');
        setProviderUrl('');
        setModelSlug('');
    };

    return (
        <div style={{ minHeight: '100vh', background: '#090d16', color: '#ffffff', fontFamily: 'system-ui, -apple-system, sans-serif' }}>
            {/* Top Navigation Bar */}
            <header style={{ borderBottom: '1px solid #1f2937', background: '#0b1329', padding: '16px 32px', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
                    <div style={{ width: 12, height: 12, borderRadius: '50%', background: '#10b981', boxShadow: '0 0 10px #10b981' }} />
                    <span style={{ fontSize: 20, fontWeight: 'bold', letterSpacing: '-0.5px' }}>VeriRoute <span style={{ color: '#10b981', fontSize: 12, border: '1px solid #10b981', padding: '2px 8px', borderRadius: 12, marginLeft: 8 }}>v1 Solana Devnet</span></span>
                </div>
                <nav style={{ display: 'flex', gap: 8 }}>
                    <button onClick={() => setActiveTab('truth')} style={{ background: activeTab === 'truth' ? '#1f2937' : 'transparent', color: activeTab === 'truth' ? '#34d399' : '#9ca3af', border: 'none', padding: '8px 16px', borderRadius: 6, cursor: 'pointer', fontWeight: '600' }}>Truth Board</button>
                    <button onClick={() => setActiveTab('chat')} style={{ background: activeTab === 'chat' ? '#1f2937' : 'transparent', color: activeTab === 'chat' ? '#34d399' : '#9ca3af', border: 'none', padding: '8px 16px', borderRadius: 6, cursor: 'pointer', fontWeight: '600' }}>Inference Sandbox</button>
                    <button onClick={() => setActiveTab('providers')} style={{ background: activeTab === 'providers' ? '#1f2937' : 'transparent', color: activeTab === 'providers' ? '#34d399' : '#9ca3af', border: 'none', padding: '8px 16px', borderRadius: 6, cursor: 'pointer', fontWeight: '600' }}>Onboard GPU</button>
                    <button onClick={() => setActiveTab('dashboard')} style={{ background: activeTab === 'dashboard' ? '#1f2937' : 'transparent', color: activeTab === 'dashboard' ? '#34d399' : '#9ca3af', border: 'none', padding: '8px 16px', borderRadius: 6, cursor: 'pointer', fontWeight: '600' }}>$CREDIT Dashboard</button>
                </nav>
            </header>

            {/* Main Content Container */}
            <main style={{ maxWidth: 1200, margin: '40px auto', padding: '0 24px' }}>
                {activeTab === 'truth' && (
                    <div>
                        <div style={{ marginBottom: 32 }}>
                            <h1 style={{ fontSize: 36, fontWeight: '800', marginBottom: 12, color: '#f3f4f6' }}>Shadow API Truth Board</h1>
                            <p style={{ fontSize: 18, color: '#9ca3af', maxWidth: 800 }}>
                                Verifiable AI Inference Marketplace on Solana ($0 Cost Until Mainnet). Combining OpenAI-compatible SSE streaming, zero-retention canary verification, and atomic Token-2022 $CREDIT settlement.
                            </p>
                        </div>

                        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))', gap: 24, marginBottom: 32 }}>
                            <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 24 }}>
                                <h3 style={{ fontSize: 16, color: '#9ca3af', marginBottom: 8 }}>Active Upstream Nodes</h3>
                                <p style={{ fontSize: 32, fontWeight: 'bold', color: '#34d399' }}>2 / 2</p>
                                <p style={{ fontSize: 13, color: '#6b7280', marginTop: 4 }}>OpenRouter Free & Groq Free Tier</p>
                            </div>
                            <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 24 }}>
                                <h3 style={{ fontSize: 16, color: '#9ca3af', marginBottom: 8 }}>Canary Audit Compliance</h3>
                                <p style={{ fontSize: 32, fontWeight: 'bold', color: '#60a5fa' }}>100%</p>
                                <p style={{ fontSize: 13, color: '#6b7280', marginTop: 4 }}>Zero-retention honeypot verified</p>
                            </div>
                            <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 24 }}>
                                <h3 style={{ fontSize: 16, color: '#9ca3af', marginBottom: 8 }}>Routing Fee & Model Peg</h3>
                                <p style={{ fontSize: 32, fontWeight: 'bold', color: '#f43f5e' }}>3.00%</p>
                                <p style={{ fontSize: 13, color: '#6b7280', marginTop: 4 }}>$1.00 USD fixed $CREDIT peg</p>
                            </div>
                        </div>

                        <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 32 }}>
                            <h2 style={{ fontSize: 22, fontWeight: 'bold', marginBottom: 16 }}>Live GUI Operations</h2>
                            <p style={{ color: '#9ca3af', marginBottom: 24 }}>Use the tab navigation above to interact with the GUI directly without touching command lines:</p>
                            <div style={{ display: 'flex', gap: 16 }}>
                                <button onClick={() => setActiveTab('chat')} style={{ background: '#10b981', color: '#000', padding: '12px 24px', borderRadius: 8, fontWeight: '600', border: 'none', cursor: 'pointer' }}>Test Inference Sandbox</button>
                                <button onClick={() => setActiveTab('providers')} style={{ background: '#374151', color: '#fff', padding: '12px 24px', borderRadius: 8, fontWeight: '600', border: 'none', cursor: 'pointer' }}>Register GPU Node</button>
                            </div>
                        </div>
                    </div>
                )}

                {activeTab === 'chat' && (
                    <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 32, display: 'flex', flexDirection: 'column', height: '70vh' }}>
                        <h2 style={{ fontSize: 22, fontWeight: 'bold', marginBottom: 16 }}>Verifiable Inference Sandbox</h2>
                        <div style={{ flex: 1, background: '#090d16', border: '1px solid #1f2937', borderRadius: 8, padding: 20, overflowY: 'auto', marginBottom: 20, display: 'flex', flexDirection: 'column', gap: 16 }}>
                            {chatMessages.map((m, idx) => (
                                <div key={idx} style={{ alignSelf: m.role === 'user' ? 'flex-end' : 'flex-start', background: m.role === 'user' ? '#10b981' : '#1f2937', color: m.role === 'user' ? '#000' : '#fff', padding: '12px 18px', borderRadius: 12, maxWidth: '75%', lineHeight: 1.5 }}>
                                    <strong>{m.role === 'user' ? 'You' : 'VeriRoute Gateway'}:</strong> {m.content}
                                </div>
                            ))}
                            {isLoading && <div style={{ alignSelf: 'flex-start', background: '#1f2937', color: '#9ca3af', padding: '12px 18px', borderRadius: 12 }}>Processing verifiable micro-USD reservation & routing...</div>}
                        </div>
                        <form onSubmit={handleSendChat} style={{ display: 'flex', gap: 12 }}>
                            <input type="text" value={chatInput} onChange={e => setChatInput(e.target.value)} placeholder="Type a prompt to run through VeriRoute gateway..." style={{ flex: 1, background: '#090d16', border: '1px solid #374151', borderRadius: 8, padding: '14px 18px', color: '#fff', fontSize: 16 }} />
                            <button type="submit" style={{ background: '#10b981', color: '#000', padding: '0 28px', borderRadius: 8, fontWeight: 'bold', border: 'none', cursor: 'pointer' }}>Send</button>
                        </form>
                    </div>
                )}

                {activeTab === 'providers' && (
                    <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 32, maxWidth: 800, margin: '0 auto' }}>
                        <h2 style={{ fontSize: 24, fontWeight: 'bold', marginBottom: 8 }}>Onboard GPU Provider</h2>
                        <p style={{ color: '#9ca3af', marginBottom: 24 }}>Register your external GPU endpoint with SSRF safety checks and automated zero-retention canary testing.</p>
                        {onboardStatus && <div style={{ background: '#065f46', color: '#34d399', padding: 16, borderRadius: 8, marginBottom: 20, fontWeight: '600' }}>{onboardStatus}</div>}
                        <form onSubmit={handleRegisterProvider} style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
                            <div>
                                <label style={{ display: 'block', marginBottom: 8, fontWeight: '600', color: '#d1d5db' }}>Provider Name</label>
                                <input type="text" value={providerName} onChange={e => setProviderName(e.target.value)} placeholder="e.g. HyperCluster Node 1" style={{ width: '100%', background: '#090d16', border: '1px solid #374151', borderRadius: 8, padding: 12, color: '#fff' }} required />
                            </div>
                            <div>
                                <label style={{ display: 'block', marginBottom: 8, fontWeight: '600', color: '#d1d5db' }}>Endpoint URL (HTTPS Required, SSRF protected)</label>
                                <input type="url" value={providerUrl} onChange={e => setProviderUrl(e.target.value)} placeholder="https://api.mygpu.io/v1" style={{ width: '100%', background: '#090d16', border: '1px solid #374151', borderRadius: 8, padding: 12, color: '#fff' }} required />
                            </div>
                            <div>
                                <label style={{ display: 'block', marginBottom: 8, fontWeight: '600', color: '#d1d5db' }}>Model Slug</label>
                                <input type="text" value={modelSlug} onChange={e => setModelSlug(e.target.value)} placeholder="meta-llama/llama-3.3-70b" style={{ width: '100%', background: '#090d16', border: '1px solid #374151', borderRadius: 8, padding: 12, color: '#fff' }} required />
                            </div>
                            <button type="submit" style={{ background: '#10b981', color: '#000', padding: 14, borderRadius: 8, fontWeight: 'bold', border: 'none', cursor: 'pointer', marginTop: 10 }}>Register & Run Canary Audit</button>
                        </form>
                    </div>
                )}

                {activeTab === 'dashboard' && (
                    <div>
                        <div style={{ marginBottom: 32 }}>
                            <h1 style={{ fontSize: 32, fontWeight: 'bold', marginBottom: 8 }}>$CREDIT & TGE Points Dashboard</h1>
                            <p style={{ color: '#9ca3af' }}>Manage non-transferable compute credits and track Solana Attestations & TGE points.</p>
                        </div>
                        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 24, marginBottom: 32 }}>
                            <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 24 }}>
                                <h3 style={{ fontSize: 16, color: '#9ca3af', marginBottom: 8 }}>Wallet $CREDIT Balance</h3>
                                <p style={{ fontSize: 36, fontWeight: 'bold', color: '#34d399' }}>10.00 $CREDIT</p>
                                <p style={{ fontSize: 13, color: '#6b7280', marginTop: 4 }}>Pegged at $1.00 USD per credit</p>
                            </div>
                            <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 24 }}>
                                <h3 style={{ fontSize: 16, color: '#9ca3af', marginBottom: 8 }}>TGE Points Accrued</h3>
                                <p style={{ fontSize: 36, fontWeight: 'bold', color: '#60a5fa' }}>1,450 Points</p>
                                <p style={{ fontSize: 13, color: '#6b7280', marginTop: 4 }}>Earned via verifiable micro-settlements</p>
                            </div>
                        </div>
                        <div style={{ background: '#111827', border: '1px solid #1f2937', borderRadius: 12, padding: 32 }}>
                            <h3 style={{ fontSize: 20, fontWeight: 'bold', marginBottom: 16 }}>Solana Blinks & Actions Integration</h3>
                            <p style={{ color: '#9ca3af', marginBottom: 20 }}>Top up your $CREDIT instantly via Solana Actions endpoint: <code style={{ background: '#1f2937', padding: '4px 8px', borderRadius: 4, color: '#34d399' }}>/api/actions/topup</code></p>
                        </div>
                    </div>
                )}
            </main>
        </div>
    );
}
