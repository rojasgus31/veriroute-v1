import { GET } from '../src/app/api/actions/topup/route';

test('Solana Action Blinks CORS and disclosure compliance', async () => {
    const req = new Request('http://localhost:3000/api/actions/topup');
    const res = await GET(req);
    
    expect(res.headers.get('Access-Control-Allow-Origin')).toBe('*');
    expect(res.headers.get('X-Action-Version')).toBe('2.1');

    const data = await res.json();
    expect(data.description).toContain('Non-transferable, non-refundable compute credits');
});
