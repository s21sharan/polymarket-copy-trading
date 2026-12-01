"use client";

import { useRouter } from "next/navigation";
import LandingNav from "@/components/LandingNav";
import LogoWordmark from "@/components/polyvest/LogoWordmark";
import Sparkline from "@/components/polyvest/Sparkline";
import BigChart from "@/components/polyvest/BigChart";
import Avatar from "@/components/polyvest/Avatar";
import LiveDot from "@/components/polyvest/LiveDot";
import { useUserCount } from "@/hooks/useUserCount";

/* ─── Ticker ─── */
function Ticker({
  items,
}: {
  items: { market: string; price: string; chg: string; dir: "up" | "down" }[];
}) {
  const row = items.map((t, i) => (
    <span
      key={i}
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 10,
        fontSize: 13,
      }}
    >
      <span className="mono" style={{ color: "#cfd1cb" }}>
        {t.market}
      </span>
      <span style={{ color: "#777" }}>·</span>
      <span
        className="serif"
        style={{
          fontSize: 18,
          color: t.dir === "up" ? "var(--lime)" : "#FF6B5B",
        }}
      >
        {t.price}
      </span>
      <span
        className="mono"
        style={{
          color: t.dir === "up" ? "var(--lime-dim)" : "#FF6B5B",
          fontSize: 11,
        }}
      >
        {t.dir === "up" ? "▲" : "▼"}
        {t.chg}
      </span>
    </span>
  ));
  return (
    <div
      style={{
        overflow: "hidden",
        borderTop: "1px solid #1f1f1f",
        borderBottom: "1px solid #1f1f1f",
        padding: "10px 0",
        background: "#0b0b0b",
      }}
    >
      <div className="ticker">
        {row}
        {row}
      </div>
    </div>
  );
}

/* ─── Stat ─── */
function Stat({ n, l }: { n: string; l: string }) {
  return (
    <div>
      <div
        className="serif tabular"
        style={{ fontSize: 40, color: "var(--lime)", lineHeight: 1 }}
      >
        {n}
      </div>
      <div
        className="mono"
        style={{
          fontSize: 10,
          color: "#9AA09A",
          marginTop: 6,
          letterSpacing: ".1em",
          textTransform: "uppercase",
        }}
      >
        {l}
      </div>
    </div>
  );
}

/* ─── Hero Preview (product preview inside hero) ─── */
function HeroPreview() {
  return (
    <div style={{ display: "grid", gridTemplateColumns: "1.6fr 1fr", gap: 14 }}>
      {/* left chart */}
      <div style={{ background: "#0a0a0a", borderRadius: 16, padding: 20 }}>
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "flex-start",
          }}
        >
          <div>
            <div
              className="mono"
              style={{
                fontSize: 10,
                color: "#9AA09A",
                letterSpacing: ".1em",
                textTransform: "uppercase",
              }}
            >
              Your portfolio · copying @whale.eth
            </div>
            <div
              className="serif tabular"
              style={{ fontSize: 60, lineHeight: 1, marginTop: 8 }}
            >
              $<span className="hl-ink" style={{ color: "#F4F4EF" }}>41,812.14</span>
            </div>
            <div
              className="mono"
              style={{ color: "var(--lime)", fontSize: 13, marginTop: 8 }}
            >
              ▲ +$1,859.48 · +4.6% today
            </div>
          </div>
          <div
            style={{
              display: "flex",
              gap: 6,
              flexWrap: "wrap",
              justifyContent: "flex-end",
            }}
          >
            {["1H", "1D", "1W", "1M", "6M", "1Y"].map((p, i) => (
              <span key={i} className={"pill" + (p === "6M" ? " active" : "")}>
                {p}
              </span>
            ))}
          </div>
        </div>
        <div style={{ marginTop: 18 }}>
          <BigChart seed="hero" h={180} />
        </div>
      </div>
      {/* right: positions */}
      <div
        style={{
          background: "#0a0a0a",
          borderRadius: 16,
          padding: 20,
          display: "flex",
          flexDirection: "column",
          gap: 10,
        }}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <div className="serif" style={{ fontSize: 22 }}>
            Live mirrors
          </div>
          <LiveDot />
        </div>
        {[
          { m: "FED rate cut June", p: "YES @ $0.71", v: "+$1,240", d: "up" },
          { m: "Trump 2028 nom", p: "NO @ $0.66", v: "+$380", d: "up" },
          { m: "OpenAI IPO 2026", p: "YES @ $0.42", v: "-$112", d: "down" },
          { m: "BTC > 200k 2027", p: "NO @ $0.82", v: "+$904", d: "up" },
        ].map((r, i) => (
          <div
            key={i}
            style={{
              padding: "10px 12px",
              background: "#141412",
              borderRadius: 10,
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
            }}
          >
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 13, fontWeight: 500 }} className="trunc">
                {r.m}
              </div>
              <div
                className="mono"
                style={{ fontSize: 11, color: "#9AA09A", marginTop: 2 }}
              >
                {r.p}
              </div>
            </div>
            <div
              className="serif tabular"
              style={{
                fontSize: 17,
                color: r.d === "up" ? "var(--lime)" : "#FF6B5B",
              }}
            >
              {r.v}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

/* ─── Vault SVG ─── */
function VaultSVG() {
  return (
    <svg viewBox="0 0 480 420" style={{ width: "100%", maxWidth: 480 }}>
      <defs>
        <linearGradient id="g1" x1="0" x2="1" y1="0" y2="1">
          <stop offset="0" stopColor="#D4F85C" />
          <stop offset="1" stopColor="#7E9E18" />
        </linearGradient>
      </defs>
      {[60, 110, 160, 210].map((r, i) => (
        <circle
          key={i}
          cx="240"
          cy="210"
          r={r}
          fill="none"
          stroke="#2a2a27"
          strokeDasharray={i % 2 ? "2 6" : "0"}
        />
      ))}
      <circle cx="240" cy="210" r="78" fill="url(#g1)" />
      <rect x="214" y="184" width="52" height="52" rx="4" fill="#0a0a0a" />
      <circle cx="240" cy="210" r="10" fill="url(#g1)" />
      <rect x="232" y="212" width="16" height="20" fill="url(#g1)" />
      <g>
        <circle cx="340" cy="120" r="18" fill="#141412" stroke="#333" />
        <text
          x="340"
          y="125"
          textAnchor="middle"
          fill="#D4F85C"
          fontSize="14"
          fontFamily="'JetBrains Mono'"
        >
          ⟲
        </text>
      </g>
      <g>
        <circle cx="108" cy="298" r="18" fill="#141412" stroke="#333" />
        <text
          x="108"
          y="303"
          textAnchor="middle"
          fill="#D4F85C"
          fontSize="14"
          fontFamily="'JetBrains Mono'"
        >
          $
        </text>
      </g>
      <g>
        <circle cx="380" cy="310" r="18" fill="#141412" stroke="#333" />
        <text
          x="380"
          y="315"
          textAnchor="middle"
          fill="#D4F85C"
          fontSize="14"
          fontFamily="'JetBrains Mono'"
        >
          ⚡
        </text>
      </g>
      <g>
        <circle cx="90" cy="110" r="18" fill="#141412" stroke="#333" />
        <text
          x="90"
          y="115"
          textAnchor="middle"
          fill="#D4F85C"
          fontSize="14"
          fontFamily="'JetBrains Mono'"
        >
          ⬡
        </text>
      </g>
      <text
        x="240"
        y="380"
        textAnchor="middle"
        fill="#666"
        fontSize="11"
        fontFamily="'JetBrains Mono'"
        letterSpacing="3"
      >
        SAFE · SESSION KEY · POLYGON
      </text>
    </svg>
  );
}

/* ─── Page ─── */
export default function LandingPage() {
  const router = useRouter();
  const userCount = useUserCount();

  return (
    <div style={{ background: "#0A0A0A", color: "var(--text)", minHeight: "100vh" }}>
      {/* sticky pill nav */}
      <LandingNav />

      {/* HERO */}
      <section className="dotbg" style={{ padding: "80px 24px 40px", position: "relative" }}>
        <div style={{ maxWidth: 1180, margin: "0 auto" }}>
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 10,
              marginBottom: 28,
            }}
          >
            <LiveDot label={`LIVE · ${userCount.toLocaleString("en-US")} TRADERS SIGNED UP`} />
          </div>

          <h1
            className="serif"
            style={{
              fontSize: "clamp(56px, 9vw, 132px)",
              lineHeight: 0.96,
              margin: 0,
              letterSpacing: "-0.03em",
              maxWidth: 1100,
            }}
          >
            Skip the <span className="hl">guesswork</span>.
            <br />
            Copy the <i>whales</i> on Polymarket.
          </h1>

          <p
            style={{
              marginTop: 28,
              fontSize: 20,
              color: "#cfd1cb",
              maxWidth: 620,
              lineHeight: 1.5,
            }}
          >
            Polyvest mirrors the moves of profitable Polymarket traders in real time.
            Pick a leader, set your size, and let your portfolio follow their edge —
            24/7.
          </p>

          <div
            style={{
              display: "flex",
              gap: 12,
              marginTop: 36,
              flexWrap: "wrap",
            }}
          >
            <button
              className="btn-lime"
              style={{ height: 54, padding: "0 26px", fontSize: 15 }}
              onClick={() => router.push("/start")}
            >
              Start copying — free
              <span>→</span>
            </button>
            <button
              className="btn-ghost"
              style={{ height: 54, padding: "0 26px", fontSize: 14 }}
              onClick={() => router.push("/dashboard/leaders")}
            >
              Browse the leaderboard
            </button>
          </div>

          {/* FLOATING PRODUCT PREVIEW */}
          <div style={{ marginTop: 80, position: "relative" }}>
            <div
              style={{
                borderRadius: 24,
                padding: 18,
                background: "linear-gradient(180deg, #1b1b1a 0%, #0f0f0e 100%)",
                border: "1px solid #262626",
                boxShadow: "0 40px 80px -30px rgba(0,0,0,.6)",
              }}
            >
              <HeroPreview />
            </div>
            {/* floating annotation */}
            <div
              className="serif"
              style={{
                position: "absolute",
                right: -10,
                top: -30,
                fontSize: 18,
                color: "#D4F85C",
                background: "#0A0A0A",
                border: "1px solid #333",
                padding: "8px 14px",
                borderRadius: 999,
                transform: "rotate(4deg)",
              }}
            >
              +47.2% YTD following @whale.eth
            </div>
          </div>
        </div>
      </section>

      {/* TICKER */}
      <div style={{ marginTop: 40 }}>
        <Ticker
          items={[
            { market: "TRUMP 2028 NOMINATION", price: "$0.34", chg: "3.2%", dir: "up" },
            { market: "FED RATE CUT JUNE", price: "$0.71", chg: "1.8%", dir: "up" },
            { market: "BTC > 200K BY 2027", price: "$0.18", chg: "0.6%", dir: "down" },
            { market: "OPENAI IPO IN 2026", price: "$0.42", chg: "4.1%", dir: "up" },
            { market: "SUPER BOWL WINNER", price: "$0.09", chg: "2.2%", dir: "down" },
            { market: "TSLA > $500 EOY", price: "$0.55", chg: "5.7%", dir: "up" },
            { market: "UK ELECTION DATE", price: "$0.62", chg: "1.1%", dir: "down" },
          ]}
        />
      </div>

      {/* HOW IT WORKS */}
      <section
        id="how"
        style={{ padding: "120px 24px 40px", maxWidth: 1180, margin: "0 auto" }}
      >
        <div
          className="mono"
          style={{
            fontSize: 11,
            color: "var(--lime-dim)",
            letterSpacing: ".22em",
            marginBottom: 14,
          }}
        >
          [ 01 — HOW IT WORKS ]
        </div>
        <h2
          className="serif"
          style={{
            fontSize: "clamp(40px, 6vw, 72px)",
            lineHeight: 1,
            margin: 0,
            maxWidth: 800,
            letterSpacing: "-0.02em",
          }}
        >
          Three steps. <span className="hl">Zero</span> spreadsheets.
        </h2>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(3, 1fr)",
            gap: 18,
            marginTop: 56,
          }}
        >
          {[
            {
              n: "01",
              t: "Find your leader",
              d: "Browse 400+ verified whales ranked by ROI, Sharpe, and win rate. Their entire trade history is on-chain and public.",
            },
            {
              n: "02",
              t: "Lock your limits",
              d: "Allocate a budget, set max position size, and pick which markets to copy. You keep custody — we just watch the chain.",
            },
            {
              n: "03",
              t: "Auto-mirror trades",
              d: "When your leader trades, we match it within ~800ms using delegated session keys. Works while you sleep.",
            },
          ].map((s, i) => (
            <div
              key={i}
              className="tc"
              style={{ padding: "32px 26px", minHeight: 260 }}
            >
              <div
                className="serif"
                style={{
                  fontSize: 72,
                  lineHeight: 1,
                  color: "var(--lime)",
                  marginBottom: 18,
                }}
              >
                {s.n}
              </div>
              <h3
                className="serif"
                style={{
                  fontSize: 28,
                  margin: "0 0 12px",
                  letterSpacing: "-0.015em",
                }}
              >
                {s.t}
              </h3>
              <p style={{ color: "#9AA09A", fontSize: 14, lineHeight: 1.5 }}>{s.d}</p>
            </div>
          ))}
        </div>
      </section>

      {/* LEADERS strip */}
      <section
        id="leaders"
        style={{ padding: "80px 24px", maxWidth: 1180, margin: "0 auto" }}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "flex-end",
            marginBottom: 28,
          }}
        >
          <div>
            <div
              className="mono"
              style={{
                fontSize: 11,
                color: "var(--lime-dim)",
                letterSpacing: ".22em",
                marginBottom: 14,
              }}
            >
              [ 02 — THIS WEEK&apos;S TOP TRADERS ]
            </div>
            <h2
              className="serif"
              style={{
                fontSize: "clamp(40px, 5vw, 64px)",
                lineHeight: 1,
                margin: 0,
                letterSpacing: "-0.02em",
              }}
            >
              Leaders you can <i>actually</i> follow
            </h2>
          </div>
          <button
            className="btn-ghost"
            onClick={() => router.push("/dashboard/leaders")}
          >
            See all 428 →
          </button>
        </div>
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(4,1fr)",
            gap: 14,
          }}
        >
          {[
            { n: "whale.eth", pnl: "+$284,912", roi: "+142%", w: "78%" },
            { n: "polymarket-sage", pnl: "+$128,430", roi: "+89%", w: "71%" },
            { n: "0xDeep", pnl: "+$94,103", roi: "+64%", w: "66%" },
            { n: "oracle-ape", pnl: "+$61,778", roi: "+47%", w: "69%" },
          ].map((l, i) => (
            <div key={i} className="tc lift" style={{ padding: 20 }}>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 10,
                  marginBottom: 12,
                }}
              >
                <Avatar seed={l.n} size={32} />
                <div style={{ fontWeight: 600, fontSize: 14 }}>@{l.n}</div>
              </div>
              <div
                className="serif tabular"
                style={{ fontSize: 28, color: "var(--lime)" }}
              >
                {l.pnl}
              </div>
              <div
                className="mono"
                style={{ fontSize: 11, color: "#9AA09A", marginTop: 4 }}
              >
                ROI {l.roi} · WIN {l.w}
              </div>
              <div style={{ marginTop: 14 }}>
                <Sparkline seed={l.n} w={220} h={40} />
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* WHY */}
      <section
        id="why"
        style={{ padding: "120px 24px", maxWidth: 1180, margin: "0 auto" }}
      >
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "1.1fr 1fr",
            gap: 60,
            alignItems: "center",
          }}
        >
          <div>
            <div
              className="mono"
              style={{
                fontSize: 11,
                color: "var(--lime-dim)",
                letterSpacing: ".22em",
                marginBottom: 14,
              }}
            >
              [ 03 — NON-CUSTODIAL BY DESIGN ]
            </div>
            <h2
              className="serif"
              style={{
                fontSize: "clamp(40px, 5vw, 72px)",
                lineHeight: 1,
                margin: 0,
                letterSpacing: "-0.02em",
              }}
            >
              Your USDC. Your wallet. <span className="hl">Our infra.</span>
            </h2>
            <p
              style={{
                color: "#9AA09A",
                fontSize: 17,
                lineHeight: 1.55,
                marginTop: 24,
                maxWidth: 520,
              }}
            >
              Funds live in a Safe wallet you own. A session key lets us match trades
              — nothing more. Revoke in one click. No seed phrases, no bridges, no
              surprises.
            </p>
            <div
              style={{
                marginTop: 28,
                display: "flex",
                gap: 24,
                flexWrap: "wrap",
              }}
            >
              <Stat n="~800ms" l="Trade-match latency" />
              <Stat n="$0.02" l="Median gas / trade" />
              <Stat n="100%" l="On-chain verifiable" />
            </div>
          </div>
          <VaultSVG />
        </div>
      </section>

      {/* FOOTER CTA */}
      <section style={{ padding: "120px 24px", textAlign: "center" }}>
        <h2
          className="serif"
          style={{
            fontSize: "clamp(48px, 8vw, 96px)",
            lineHeight: 1,
            margin: 0,
            letterSpacing: "-0.02em",
          }}
        >
          Trade like a <span className="hl">whale</span>,
          <br />
          <i>without being one.</i>
        </h2>
        <button
          className="btn-lime"
          style={{ height: 58, padding: "0 30px", fontSize: 15, marginTop: 36 }}
          onClick={() => router.push("/start")}
        >
          Start copying now →
        </button>
      </section>

      <footer
        style={{
          borderTop: "1px solid #1f1f1f",
          padding: "40px 24px",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          maxWidth: 1180,
          margin: "0 auto",
          flexWrap: "wrap",
          gap: 20,
        }}
      >
        <LogoWordmark size={18} />
        <div className="mono" style={{ fontSize: 11, color: "#666" }}>
          © 2026 POLYVEST · NON-CUSTODIAL COPY TRADING · BUILT ON POLYGON
        </div>
      </footer>
    </div>
  );
}
