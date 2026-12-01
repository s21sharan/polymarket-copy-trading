import UserCounter from "@/components/UserCounter";
import { getUserCount } from "@/lib/userCount";

export const revalidate = 30;

const GITHUB = process.env.NEXT_PUBLIC_GITHUB_URL || "https://github.com/s21sharan/polymarket-copy-trading";
const APP = process.env.NEXT_PUBLIC_APP_URL || "";

const pipeline = [
  { svc: "chain_watcher", what: "Detects leader trades from the Polymarket Data API and emits position deltas" },
  { svc: "portfolio_engine", what: "Scales each delta to the follower's allocation and builds a rebalance plan" },
  { svc: "execution_engine", what: "Runs risk checks against a live order-book cache and emits order intents" },
  { svc: "order_router", what: "Signs with the follower's session key and submits FAK orders to the CLOB" },
  { svc: "clob_ws · fill_poller", what: "Tracks books and fills, updates positions, retries partial fills" },
];

const features = [
  {
    title: "Non-custodial, always on",
    body: "Funds stay in each user's Safe proxy wallet. A scoped, expiring session key signs orders so copies run while you're offline, and you can revoke it any time.",
  },
  {
    title: "Proportional sizing",
    body: "Every leader move is scaled to your bankroll: target = (your allocation ÷ leader bankroll) × leader position. You follow the strategy, not the dollar amount.",
  },
  {
    title: "Risk rules per relationship",
    body: "Per-market and total exposure caps, daily loss limits, minimum liquidity, and a price-deviation guard stop bad fills before they're signed.",
  },
  {
    title: "Idempotent by design",
    body: "Deltas are deduplicated on (tx_hash, token_id), DB writes roll back when a Redis publish fails, and retries re-check order state, so a crash never doubles an order.",
  },
  {
    title: "Self-healing state",
    body: "A reconciler periodically compares stored positions with on-chain reality and corrects drift or missed events.",
  },
  {
    title: "Trader discovery",
    body: "A ranked leaderboard of ~950 profitable traders across seven categories, scored for ROI, Sortino, drawdown and red flags, plus a live whale-trade feed.",
  },
];

const stack = [
  ["Backend", "Rust · Tokio · Axum · sqlx"],
  ["Messaging", "Redis Streams (consumer groups)"],
  ["Database", "Postgres (Supabase)"],
  ["On-chain", "Polygon · Safe · Solidity session-key module · EIP-712"],
  ["Frontend", "Next.js · React · TypeScript · Tailwind"],
  ["Infra", "Docker Compose · Vercel"],
];

export default async function Page() {
  const { count } = await getUserCount();

  return (
    <main>
      <nav className="nav wrap">
        <span className="brand">
          <span className="brand__mark" aria-hidden>◆</span> Polyvest
        </span>
        <div className="nav__links">
          <a href="#how">How it works</a>
          <a href="#stack">Stack</a>
          <a href={GITHUB} target="_blank" rel="noreferrer">GitHub</a>
        </div>
      </nav>

      <section className="hero wrap">
        <p className="eyebrow">Copy trading for Polymarket</p>
        <h1>
          Follow the best traders.
          <br />
          <span className="accent">Automatically.</span>
        </h1>
        <p className="lede">
          Pick a leader, set your bankroll and limits, and Polyvest mirrors their positions into your
          wallet, sized to your rules and signed with a session key you control.
        </p>
        <UserCounter initial={count} />
        <div className="cta">
          {APP && (
            <a className="btn btn--primary" href={APP} target="_blank" rel="noreferrer">
              Launch app
            </a>
          )}
          <a className={`btn ${APP ? "btn--ghost" : "btn--primary"}`} href={GITHUB} target="_blank" rel="noreferrer">
            View source
          </a>
        </div>
      </section>

      <section className="stats wrap">
        <div className="stat"><span className="stat__n">$250K+</span><span className="stat__l">in contracts traded</span></div>
        <div className="stat"><span className="stat__n">8</span><span className="stat__l">Rust services</span></div>
        <div className="stat"><span className="stat__n">&lt;1.5s</span><span className="stat__l">trade seen → order sent (p95 target)</span></div>
        <div className="stat"><span className="stat__n">0</span><span className="stat__l">custody of user funds</span></div>
      </section>

      <section id="how" className="section wrap">
        <h2>How a copy happens</h2>
        <p className="section__sub">
          Each stage is its own Rust service, connected by Redis Streams with consumer groups, so any
          stage can restart without losing or repeating work.
        </p>
        <ol className="pipeline">
          {pipeline.map((p, i) => (
            <li key={p.svc} className="pipeline__step">
              <span className="pipeline__i">{String(i + 1).padStart(2, "0")}</span>
              <code className="pipeline__svc">{p.svc}</code>
              <span className="pipeline__what">{p.what}</span>
            </li>
          ))}
        </ol>
      </section>

      <section className="section wrap">
        <h2>Built for real money</h2>
        <div className="grid">
          {features.map((f) => (
            <article key={f.title} className="card">
              <h3>{f.title}</h3>
              <p>{f.body}</p>
            </article>
          ))}
        </div>
      </section>

      <section id="stack" className="section wrap">
        <h2>Tech stack</h2>
        <dl className="stack">
          {stack.map(([k, v]) => (
            <div key={k} className="stack__row">
              <dt>{k}</dt>
              <dd>{v}</dd>
            </div>
          ))}
        </dl>
      </section>

      <footer className="footer wrap">
        <span>© {new Date().getFullYear()} Polyvest · Sharan Subramanian</span>
        <a href={GITHUB} target="_blank" rel="noreferrer">github.com/s21sharan/polymarket-copy-trading</a>
      </footer>
    </main>
  );
}
