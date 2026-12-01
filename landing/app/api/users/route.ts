import { NextResponse } from "next/server";
import { getUserCount } from "@/lib/userCount";

export const dynamic = "force-dynamic";

export async function GET() {
  const data = await getUserCount();
  return NextResponse.json(data, {
    headers: { "Cache-Control": "public, s-maxage=15, stale-while-revalidate=60" },
  });
}
