import { NextResponse } from 'next/server';

export async function GET(req: Request) {
    const headers = {
        'Access-Control-Allow-Origin': '*',
        'Access-Control-Allow-Methods': 'GET,POST,OPTIONS',
        'X-Action-Version': '2.2',
        'X-Blockchain-Ids': 'solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1'
    };

    const payload = {
        title: "Top-up SunRoute Compute Credits (USDC)",
        icon: new URL("/favicon.svg", req.url).toString(),
        description: "Fund verifiable zero-retention AI inference credits on Solana (1 USDC = $1.00 compute; non-transferable, non-refundable prepaid credits).",
        label: "Activate 10 USDC",
        links: {
            actions: [
                {
                    label: "Top up 10 USDC ($10.00)",
                    href: "/api/actions/topup?amount=10"
                }
            ]
        }
    };

    return NextResponse.json(payload, { headers });
}

export async function OPTIONS() {
    return new NextResponse(null, {
        headers: {
            'Access-Control-Allow-Origin': '*',
            'Access-Control-Allow-Methods': 'GET,POST,OPTIONS',
            'X-Action-Version': '2.2',
            'X-Blockchain-Ids': 'solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1'
        }
    });
}
