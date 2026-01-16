import { NextRequest, NextResponse } from "next/server";
import {
  BuilderApiKeyCreds,
  buildHmacSignature,
} from "@polymarket/builder-signing-sdk";

const credentials: BuilderApiKeyCreds = {
  key: process.env.POLYMARKET_BUILDER_API_KEY ?? "",
  secret: process.env.POLYMARKET_BUILDER_SECRET ?? "",
  passphrase: process.env.POLYMARKET_BUILDER_PASSPHRASE ?? "",
};

export async function POST(request: NextRequest) {
  const { method, path, body } = await request.json();
  const sigTimestamp = Date.now().toString();

  if (!credentials.key || !credentials.secret || !credentials.passphrase) {
    return NextResponse.json(
      { error: "Builder credentials are missing." },
      { status: 500 }
    );
  }

  const signature = buildHmacSignature(
    credentials.secret,
    parseInt(sigTimestamp, 10),
    method,
    path,
    body
  );

  return NextResponse.json({
    POLY_BUILDER_SIGNATURE: signature,
    POLY_BUILDER_TIMESTAMP: sigTimestamp,
    POLY_BUILDER_API_KEY: credentials.key,
    POLY_BUILDER_PASSPHRASE: credentials.passphrase,
  });
}
