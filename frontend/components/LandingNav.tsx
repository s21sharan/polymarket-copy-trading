"use client";

import { useRouter } from "next/navigation";
import LogoWordmark from "@/components/polyvest/LogoWordmark";

export default function LandingNav() {
  const router = useRouter();

  return (
    <div
      style={{
        position: "sticky",
        top: 0,
        zIndex: 20,
        display: "flex",
        justifyContent: "center",
        padding: "16px 20px",
      }}
    >
      <nav
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          width: "100%",
          maxWidth: 1100,
          height: 58,
          padding: "0 22px",
          borderRadius: 999,
          background: "rgba(15,15,15,.78)",
          backdropFilter: "blur(14px)",
          border: "1px solid #222",
        }}
      >
        <LogoWordmark size={22} />
        <div style={{ display: "flex", gap: 28, fontSize: 13, color: "#cfd1cb" }}>
          <a
            onClick={() =>
              document.getElementById("how")?.scrollIntoView({ behavior: "smooth" })
            }
            style={{ cursor: "pointer" }}
          >
            How it works
          </a>
          <a
            onClick={() =>
              document.getElementById("leaders")?.scrollIntoView({ behavior: "smooth" })
            }
            style={{ cursor: "pointer" }}
          >
            Leaders
          </a>
          <a
            onClick={() =>
              document.getElementById("why")?.scrollIntoView({ behavior: "smooth" })
            }
            style={{ cursor: "pointer" }}
          >
            Why
          </a>
          <a onClick={() => router.push("/dashboard")} style={{ cursor: "pointer" }}>
            Product
          </a>
        </div>
        <button className="btn-lime" onClick={() => router.push("/start")}>
          Start copying →
        </button>
      </nav>
    </div>
  );
}
