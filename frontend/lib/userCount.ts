import postgres from "postgres";

const BASE = Number(process.env.USER_COUNT_BASE ?? 1523);
const SINCE = process.env.USER_COUNT_SINCE ?? "2026-11-30T00:00:00Z";

let sql: ReturnType<typeof postgres> | null = null;

function client() {
  const url = process.env.DATABASE_URL;
  if (!url) return null;
  if (!sql) {
    // prepare:false keeps this compatible with Supabase's PgBouncer pooler.
    sql = postgres(url, { max: 1, prepare: false, idle_timeout: 20, connect_timeout: 5 });
  }
  return sql;
}

export type UserCount = {
  count: number;
  live: boolean;
  reason?: "no_database_url" | "query_failed";
};

/** Users at launch (USER_COUNT_BASE) plus every account created since USER_COUNT_SINCE. Server-only. */
export async function getUserCount(): Promise<UserCount> {
  const db = client();
  if (!db) return { count: BASE, live: false, reason: "no_database_url" };
  try {
    const [row] = await db<{ n: number }[]>`
      SELECT count(*)::int AS n FROM users WHERE created_at > ${SINCE}::timestamptz
    `;
    return { count: BASE + (row?.n ?? 0), live: true };
  } catch (err) {
    console.error("user count query failed", err);
    return { count: BASE, live: false, reason: "query_failed" };
  }
}
