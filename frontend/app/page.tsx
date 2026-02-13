"use client";

import { useRouter } from "next/navigation";
import LandingNav from "@/components/LandingNav";
import {
  motion,
  useInView,
  useScroll,
  useTransform,
  useMotionValueEvent,
} from "framer-motion";
import { useRef, useState } from "react";

/* ─── animation helpers ─── */
const fadeUp = {
  hidden: { opacity: 0, y: 30 },
  visible: { opacity: 1, y: 0 },
};

const stagger = {
  visible: { transition: { staggerChildren: 0.15 } },
};

function Section({
  children,
  className = "",
  id,
}: {
  children: React.ReactNode;
  className?: string;
  id?: string;
}) {
  const ref = useRef<HTMLElement>(null);
  const inView = useInView(ref, { once: true, margin: "-80px" });
  return (
    <motion.section
      ref={ref}
      id={id}
      initial="hidden"
      animate={inView ? "visible" : "hidden"}
      variants={fadeUp}
      transition={{ duration: 0.6, ease: "easeOut" }}
      className={className}
    >
      {children}
    </motion.section>
  );
}

/* ─── dub-style squares background (CSS pattern + radial mask) ─── */
function SquaresBackground() {
  return (
    <div
      className="pointer-events-none fixed inset-0 z-0"
      style={{
        backgroundImage: `
          radial-gradient(rgba(200, 149, 108, 0.25) 1px, transparent 1px),
          radial-gradient(rgba(200, 149, 108, 0.15) 1px, transparent 1px)
        `,
        backgroundSize: "16px 16px, 24px 24px",
        backgroundPosition: "0 0, 8px 8px",
        maskImage:
          "radial-gradient(ellipse 70% 50% at 50% 35%, black 10%, transparent 70%)",
        WebkitMaskImage:
          "radial-gradient(ellipse 70% 50% at 50% 35%, black 10%, transparent 70%)",
      }}
    />
  );
}

/* ─── scroll-driven chart section ─── */
function ChartTransition() {
  const containerRef = useRef<HTMLDivElement>(null);
  const { scrollYProgress } = useScroll({
    target: containerRef,
    offset: ["start end", "end start"],
  });

  // Phase: 0→0.4 = red chart draws in, 0.4→0.6 = crossfade, 0.6→1.0 = green chart full
  const redOpacity = useTransform(scrollYProgress, [0.15, 0.35, 0.45, 0.55], [0, 1, 1, 0]);
  const redPathLength = useTransform(scrollYProgress, [0.1, 0.4], [0, 1]);
  const greenOpacity = useTransform(scrollYProgress, [0.4, 0.55, 0.8], [0, 1, 1]);
  const greenPathLength = useTransform(scrollYProgress, [0.4, 0.7], [0, 1]);
  const labelProgress = useTransform(scrollYProgress, [0.4, 0.55], [0, 1]);

  const [phase, setPhase] = useState<"red" | "green">("red");
  useMotionValueEvent(labelProgress, "change", (v) => {
    setPhase(v > 0.5 ? "green" : "red");
  });

  return (
    <div ref={containerRef} className="min-h-[90vh] flex items-center justify-center px-6">
      <div className="sticky top-[20vh] w-full max-w-[800px]">
        <div className="rounded-2xl border border-[#262626] bg-[#141414]/60 backdrop-blur-sm p-8 sm:p-12">
          {/* Label that transitions */}
          <div className="mb-6 min-h-[3.5rem]">
            <motion.p
              animate={{ opacity: phase === "red" ? 1 : 0, y: phase === "red" ? 0 : -10 }}
              transition={{ duration: 0.35 }}
              className="text-[#a3a3a3] text-xl font-medium absolute"
            >
              Stop trading on gut feelings&hellip;
            </motion.p>
            <motion.p
              animate={{ opacity: phase === "green" ? 1 : 0, y: phase === "green" ? 0 : 10 }}
              transition={{ duration: 0.35 }}
              className="text-[#fafafa] text-xl font-medium"
            >
              Start copying proven traders instead.
            </motion.p>
          </div>

          {/* Chart area */}
          <div className="relative h-[200px] sm:h-[240px]">
            {/* Red declining chart */}
            <motion.svg
              viewBox="0 0 500 160"
              className="absolute inset-0 w-full h-full"
              fill="none"
              style={{ opacity: redOpacity }}
            >
              {/* Grid lines */}
              {[40, 80, 120].map((y) => (
                <line
                  key={y}
                  x1="0"
                  y1={y}
                  x2="500"
                  y2={y}
                  stroke="rgba(255,255,255,0.04)"
                  strokeWidth="1"
                />
              ))}
              {/* Area fill */}
              <motion.path
                d="M0 30 Q40 25 80 50 T180 65 Q230 80 280 95 T380 110 Q430 125 500 140 V160 H0 Z"
                fill="rgba(239, 68, 68, 0.08)"
                style={{ pathLength: redPathLength }}
              />
              {/* Main line */}
              <motion.path
                d="M0 30 Q40 25 80 50 T180 65 Q230 80 280 95 T380 110 Q430 125 500 140"
                stroke="#ef4444"
                strokeWidth={2.5}
                strokeLinecap="round"
                strokeLinejoin="round"
                style={{ pathLength: redPathLength }}
              />
            </motion.svg>

            {/* Green ascending chart */}
            <motion.svg
              viewBox="0 0 500 160"
              className="absolute inset-0 w-full h-full"
              fill="none"
              style={{ opacity: greenOpacity }}
            >
              {/* Grid lines */}
              {[40, 80, 120].map((y) => (
                <line
                  key={y}
                  x1="0"
                  y1={y}
                  x2="500"
                  y2={y}
                  stroke="rgba(255,255,255,0.04)"
                  strokeWidth="1"
                />
              ))}
              {/* Area fill */}
              <motion.path
                d="M0 140 Q40 130 80 115 T180 90 Q230 70 280 55 T380 35 Q430 22 500 15 V160 H0 Z"
                fill="rgba(34, 211, 238, 0.08)"
                style={{ pathLength: greenPathLength }}
              />
              {/* Main line */}
              <motion.path
                d="M0 140 Q40 130 80 115 T180 90 Q230 70 280 55 T380 35 Q430 22 500 15"
                stroke="#22d3ee"
                strokeWidth={2.5}
                strokeLinecap="round"
                strokeLinejoin="round"
                style={{ pathLength: greenPathLength }}
              />
            </motion.svg>
          </div>

          <p className="mt-5 text-center text-[#525252] text-xs">
            For illustrative purposes only
          </p>
        </div>
      </div>
    </div>
  );
}

/* ─── icons for features ─── */
function LockIcon() {
  return (
    <svg
      width="28"
      height="28"
      viewBox="0 0 24 24"
      fill="none"
      stroke="#C8956C"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <rect x="3" y="11" width="18" height="11" rx="2" ry="2" />
      <path d="M7 11V7a5 5 0 0110 0v4" />
    </svg>
  );
}

function ZapIcon() {
  return (
    <svg
      width="28"
      height="28"
      viewBox="0 0 24 24"
      fill="none"
      stroke="#C8956C"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" />
    </svg>
  );
}

function PolygonIcon({ size = 28 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="#C8956C"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M16.5 5.5L20 8v8l-3.5 2.5L10 15V9l6.5-3.5z" />
      <path d="M10 9L4 12.5V17l6 3.5" />
    </svg>
  );
}

/* ─── step icons for How It Works ─── */
function EmailIcon() {
  return (
    <svg
      width="48"
      height="48"
      viewBox="0 0 48 48"
      fill="none"
      stroke="#C8956C"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <rect x="6" y="12" width="36" height="24" rx="4" />
      <path d="M6 16l18 12 18-12" />
    </svg>
  );
}

function SearchIcon() {
  return (
    <svg
      width="48"
      height="48"
      viewBox="0 0 48 48"
      fill="none"
      stroke="#C8956C"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <circle cx="22" cy="22" r="10" />
      <path d="M30 30l8 8" />
      <path d="M18 20h8M18 24h5" />
    </svg>
  );
}

function SyncIcon() {
  return (
    <svg
      width="48"
      height="48"
      viewBox="0 0 48 48"
      fill="none"
      stroke="#C8956C"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M34 14H14v8" />
      <path d="M14 34h20v-8" />
      <path d="M14 14l20 20" />
    </svg>
  );
}

/* ─── page ─── */
export default function LandingPage() {
  const router = useRouter();

  return (
    <main className="min-h-screen bg-[#0a0a0a] flex flex-col relative">
      {/* Dub-style scattered squares background */}
      <SquaresBackground />

      <LandingNav />

      {/* ========== 1. HERO ========== */}
      <Section className="relative flex flex-col items-center justify-center px-6 pt-36 pb-24 sm:pt-44 sm:pb-32 text-center">
        {/* Badge */}
        <motion.div
          variants={fadeUp}
          className="inline-flex items-center gap-2 px-4 py-2 rounded-full border border-[#262626] bg-[#141414]/80 text-sm text-[#a3a3a3] mb-8"
        >
          <PolygonIcon size={16} />
          <span>Built on Polygon</span>
        </motion.div>

        {/* Heading */}
        <motion.h1
          variants={stagger}
          initial="hidden"
          animate="visible"
          style={{ fontFamily: "var(--font-instrument)" }}
          className="text-[#fafafa] text-5xl sm:text-6xl md:text-[80px] font-normal tracking-tight leading-[1.08] max-w-4xl"
        >
          {"Copy-trade any trader on Polymarket".split(" ").map((word, i) => (
            <motion.span
              key={i}
              variants={fadeUp}
              transition={{ duration: 0.5, delay: i * 0.08 }}
              className="inline-block mr-[0.3em]"
            >
              {word}
            </motion.span>
          ))}
        </motion.h1>

        {/* Subtitle */}
        <motion.p
          variants={fadeUp}
          transition={{ delay: 0.5 }}
          initial="hidden"
          animate="visible"
          className="mt-6 text-[#a3a3a3] text-lg sm:text-xl max-w-xl leading-relaxed"
        >
          PolyCopy mirrors the moves of any Polymarket trader automatically.
          Pick a wallet, set your allocation, and your portfolio follows their
          trades in real-time.
        </motion.p>

        {/* CTA */}
        <motion.button
          variants={fadeUp}
          transition={{ delay: 0.7 }}
          initial="hidden"
          animate="visible"
          type="button"
          onClick={() => router.push("/start")}
          className="mt-10 inline-flex items-center gap-2 h-14 px-8 rounded-full bg-[#C8956C] text-[#0a0a0a] font-semibold text-base hover:bg-[#D4A97E] transition-colors cursor-pointer"
        >
          Start copying now
          <span className="text-sm">&raquo;</span>
        </motion.button>
      </Section>

      {/* ========== 2. CHART COMPARISON (scroll-driven) ========== */}
      <ChartTransition />

      {/* ========== 3. HOW IT WORKS ========== */}
      <section
        id="how-it-works"
        className="grid-pattern relative px-6 py-24 sm:py-32 flex flex-col items-center"
      >
        <Section className="text-center mb-16">
          <p className="text-[#C8956C] text-xs font-semibold uppercase tracking-widest mb-3">
            How it works
          </p>
          <h2 style={{ fontFamily: "var(--font-instrument)" }} className="text-[#fafafa] text-3xl sm:text-4xl md:text-5xl font-normal tracking-tight">
            Your edge, automated
          </h2>
        </Section>

        <div className="w-full max-w-[1000px] flex flex-col gap-20">
          {/* Step 1 */}
          <Section className="flex flex-col md:flex-row items-center gap-10 md:gap-16">
            <div className="flex-shrink-0 w-24 h-24 rounded-2xl border border-[#262626] bg-[#141414] flex items-center justify-center">
              <EmailIcon />
            </div>
            <div>
              <p className="text-[#C8956C] text-xs font-semibold uppercase tracking-widest mb-2">
                Step 1
              </p>
              <h3 style={{ fontFamily: "var(--font-instrument)" }} className="text-[#fafafa] text-2xl font-normal mb-3">
                Sign up in seconds
              </h3>
              <p className="text-[#a3a3a3] text-base leading-relaxed max-w-lg">
                Create an account with just your email. We deploy a smart
                contract wallet &mdash; no seed phrases, no extensions.
              </p>
            </div>
          </Section>

          {/* Step 2 */}
          <Section className="flex flex-col md:flex-row-reverse items-center gap-10 md:gap-16">
            <div className="flex-shrink-0 w-24 h-24 rounded-2xl border border-[#262626] bg-[#141414] flex items-center justify-center">
              <SearchIcon />
            </div>
            <div className="md:text-right">
              <p className="text-[#C8956C] text-xs font-semibold uppercase tracking-widest mb-2">
                Step 2
              </p>
              <h3 style={{ fontFamily: "var(--font-instrument)" }} className="text-[#fafafa] text-2xl font-normal mb-3">
                Pick any trader to copy
              </h3>
              <p className="text-[#a3a3a3] text-base leading-relaxed max-w-lg md:ml-auto">
                Enter any Polymarket wallet address. Browse their positions,
                review their track record, then hit copy.
              </p>
            </div>
          </Section>

          {/* Step 3 */}
          <Section className="flex flex-col md:flex-row items-center gap-10 md:gap-16">
            <div className="flex-shrink-0 w-24 h-24 rounded-2xl border border-[#262626] bg-[#141414] flex items-center justify-center">
              <SyncIcon />
            </div>
            <div>
              <p className="text-[#C8956C] text-xs font-semibold uppercase tracking-widest mb-2">
                Step 3
              </p>
              <h3 style={{ fontFamily: "var(--font-instrument)" }} className="text-[#fafafa] text-2xl font-normal mb-3">
                Sit back, trades mirror automatically
              </h3>
              <p className="text-[#a3a3a3] text-base leading-relaxed max-w-lg">
                When your leader trades, your portfolio rebalances
                proportionally within seconds. Always on, even while you sleep.
              </p>
            </div>
          </Section>
        </div>
      </section>

      {/* ========== 4. FEATURES / TRUST ========== */}
      <Section
        id="features"
        className="relative px-6 py-24 sm:py-32 flex flex-col items-center"
      >
        <div className="text-center mb-14">
          <p className="text-[#C8956C] text-xs font-semibold uppercase tracking-widest mb-3">
            Why PolyCopy
          </p>
          <h2 style={{ fontFamily: "var(--font-instrument)" }} className="text-[#fafafa] text-3xl sm:text-4xl md:text-5xl font-normal tracking-tight mb-4">
            Built for speed. Designed for trust.
          </h2>
          <p className="text-[#a3a3a3] text-lg max-w-xl mx-auto leading-relaxed">
            Your funds stay in your wallet. Session keys let us trade on your
            behalf without ever taking custody.
          </p>
        </div>

        <motion.div
          variants={stagger}
          initial="hidden"
          whileInView="visible"
          viewport={{ once: true, margin: "-60px" }}
          className="grid grid-cols-1 sm:grid-cols-3 gap-6 w-full max-w-[1000px]"
        >
          {[
            {
              icon: <LockIcon />,
              title: "Non-Custodial",
              desc: "Your USDC stays in your Safe wallet. Session key delegation means you\u2019re always in control.",
            },
            {
              icon: <ZapIcon />,
              title: "Sub-Second Latency",
              desc: "Leader trade detected to order submitted in under 1.5 seconds. Minimal slippage on every fill.",
            },
            {
              icon: <PolygonIcon />,
              title: "Built on Polygon",
              desc: "Low gas fees, fast confirmations. The same chain Polymarket runs on \u2014 no bridging required.",
            },
          ].map((f) => (
            <motion.div
              key={f.title}
              variants={fadeUp}
              transition={{ duration: 0.5 }}
              className="rounded-2xl border border-[#262626] bg-[#141414]/60 p-7 flex flex-col gap-4"
            >
              <div className="w-12 h-12 rounded-xl border border-[#262626] bg-[#0a0a0a] flex items-center justify-center">
                {f.icon}
              </div>
              <h3 className="text-[#fafafa] text-lg font-semibold">
                {f.title}
              </h3>
              <p className="text-[#a3a3a3] text-sm leading-relaxed">
                {f.desc}
              </p>
            </motion.div>
          ))}
        </motion.div>
      </Section>

      {/* ========== 5. BOTTOM CTA ========== */}
      <Section className="relative px-6 py-24 sm:py-32 flex flex-col items-center text-center">
        <h2 style={{ fontFamily: "var(--font-instrument)" }} className="text-[#fafafa] text-3xl sm:text-4xl md:text-5xl font-normal tracking-tight mb-8">
          Ready to copy smarter traders?
        </h2>
        <button
          type="button"
          onClick={() => router.push("/start")}
          className="inline-flex items-center gap-2 h-14 px-8 rounded-full bg-[#C8956C] text-[#0a0a0a] font-semibold text-base hover:bg-[#D4A97E] transition-colors cursor-pointer"
        >
          Start copying now
          <span className="text-sm">&raquo;</span>
        </button>
      </Section>

      {/* ========== 6. FOOTER ========== */}
      <footer className="relative border-t border-[#262626]/60 px-6 py-12 flex flex-col items-center gap-6 text-center">
        <span style={{ fontFamily: "var(--font-instrument)" }} className="text-xl font-normal text-[#fafafa]">
          polycopy
        </span>
        <p className="text-[#737373] text-sm max-w-md">
          Non-custodial copy-trading for Polymarket.
        </p>
        <div className="flex items-center gap-6 text-sm text-[#737373]">
          <a
            href="#how-it-works"
            className="hover:text-[#fafafa] transition-colors"
          >
            How it works
          </a>
          <a
            href="#features"
            className="hover:text-[#fafafa] transition-colors"
          >
            Features
          </a>
          <a href="#faq" className="hover:text-[#fafafa] transition-colors">
            FAQ
          </a>
        </div>
        <p className="text-[#525252] text-xs">
          &copy; {new Date().getFullYear()} PolyCopy. All rights reserved.
        </p>
      </footer>
    </main>
  );
}
