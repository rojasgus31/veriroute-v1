import { NextResponse } from 'next/server';

export async function GET(req: Request) {
    const headers = {
        'Access-Control-Allow-Origin': '*',
        'Access-Control-Allow-Methods': 'GET,POST,OPTIONS',
        'X-Action-Version': '2.1',
        'X-Blockchain-Ids': 'solana:devnet'
    };

    const payload = {
        title: "Top-up VeriRoute $CREDIT",
        icon: "https://veriroute.ai/icon.png",
        description: "Burn $CREDIT tokens on Solana to fund verifiable AI inference credits (Non-transferable, non-refundable compute credits).",
        label: "Burn $CREDIT",
        links: {
            actions: [
                {
                    label: "Top up 10 $CREDIT",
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
            'X-Action-Version': '2.1',
            'X-Blockchain-Ids': 'solana:devnet'
        }
    });
}
