import { NextRequest, NextResponse } from "next/server";
import crypto from "crypto";

const ETH_ADDRESS_REGEX = /^0x[a-fA-F0-9]{40}$/;

function isEvmAddress(address: string): boolean {
  return ETH_ADDRESS_REGEX.test(address);
}

export async function GET(request: NextRequest) {
  const address = request.nextUrl.searchParams.get("address");
  if (!address || !isEvmAddress(address)) {
    return NextResponse.json(
      { error: "Valid wallet address (0x...) is required" },
      { status: 400 }
    );
  }

  const apiKey = process.env.NEXT_PUBLIC_MOONPAY_PUBLIC_KEY ?? process.env.MOONPAY_PUBLIC_KEY;
  const secretKey = process.env.MOONPAY_SECRET_KEY;

  if (!apiKey) {
    return NextResponse.json(
      {
        error: "MoonPay is not configured",
        details: "Set NEXT_PUBLIC_MOONPAY_PUBLIC_KEY (or MOONPAY_PUBLIC_KEY) to enable Buy with card.",
      },
      { status: 503 }
    );
  }

  const isSandbox = apiKey.startsWith("pk_test_");
  const baseUrl = isSandbox
    ? "https://buy-sandbox.moonpay.com"
    : "https://buy.moonpay.com";

  const params = new URLSearchParams({
    apiKey,
    currencyCode: "usdc_polygon",
    walletAddress: address,
  });
  const queryString = `?${params.toString()}`;

  // MoonPay requires a signed URL when walletAddress is set (production).
  let url: string;
  if (secretKey) {
    const signature = crypto
      .createHmac("sha256", secretKey)
      .update(queryString)
      .digest("base64");
    url = `${baseUrl}${queryString}&signature=${encodeURIComponent(signature)}`;
  } else {
    url = `${baseUrl}${queryString}`;
    if (!isSandbox) {
      console.warn(
        "[deposit] MOONPAY_SECRET_KEY not set; MoonPay may reject unsigned production URLs."
      );
    }
  }

  return NextResponse.json({ url });
}
