"use client";

import Link from "next/link";
import { motion } from "framer-motion";

export default function LandingNav() {
  return (
    <div className="fixed top-0 left-0 right-0 z-50 flex justify-center px-4 pt-4">
      <motion.nav
        initial={{ opacity: 0, y: -20 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.6, ease: "easeOut" }}
        className="flex items-center justify-between w-full max-w-[1100px] h-14 px-6 rounded-full bg-[#141414]/70 backdrop-blur-xl border border-[#262626]/60"
      >
        {/* Logo */}
        <Link
          href="/"
          style={{ fontFamily: "var(--font-instrument)" }}
          className="text-[20px] font-normal text-[#fafafa] tracking-tight"
        >
          polycopy
        </Link>

        {/* Center anchor links */}
        <div className="hidden sm:flex items-center gap-7">
          <a
            href="#how-it-works"
            className="text-sm text-[#a3a3a3] hover:text-[#fafafa] transition-colors"
          >
            How it works
          </a>
          <a
            href="#features"
            className="text-sm text-[#a3a3a3] hover:text-[#fafafa] transition-colors"
          >
            Features
          </a>
          <a
            href="#faq"
            className="text-sm text-[#a3a3a3] hover:text-[#fafafa] transition-colors"
          >
            FAQ
          </a>
        </div>

        {/* CTA */}
        <Link
          href="/start"
          className="h-9 px-5 rounded-full bg-[#C8956C] text-[#0a0a0a] text-sm font-semibold flex items-center justify-center gap-1.5 hover:bg-[#D4A97E] transition-colors"
        >
          Start copying
          <span className="text-xs">&raquo;</span>
        </Link>
      </motion.nav>
    </div>
  );
}
