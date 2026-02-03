"use client";

import { useState, useEffect, useCallback } from "react";
import { useRouter } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import useSessionKeyAuthorization from "@/hooks/useSessionKeyAuthorization";
import { createSessionKey, type CreateSessionKeyResponse } from "@/lib/api";
import RelationshipSetup from "@/components/RelationshipSetup";
import SessionKeyManager from "@/components/SessionKeyManager";

export default function TradePage() {
  const router = useRouter();
  const { safeAddress } = useWallet();
  const { checkAuthorization } = useSessionKeyAuthorization();
  const [leaderAddressInput, setLeaderAddressInput] = useState("");
  const [sessionKey, setSessionKey] = useState<CreateSessionKeyResponse | null>(null);
  const [isAuthorized, setIsAuthorized] = useState(false);

  useEffect(() => {
    if (!sessionKey?.public_key) return;
    checkAuthorization(sessionKey.public_key).then(setIsAuthorized);
  }, [sessionKey?.public_key, checkAuthorization]);

  const handleRelationshipCreated = (id: string) => {
    localStorage.setItem("relationshipId", id);
  };

  const handleRelationshipActivated = () => {
    router.push("/dashboard");
  };

  const handleCreateSessionKey = useCallback(
    async (relationshipId: string) => {
      if (!safeAddress) return;
      const key = await createSessionKey({
        follower_wallet_address: safeAddress,
        relationship_id: relationshipId,
      });
      setSessionKey(key);
    },
    [safeAddress]
  );

  return (
    <div className="space-y-8">
      <div>
        <h1 className="text-[#fafafa] font-semibold text-xl">Trade</h1>
        <p className="text-[#737373] text-sm mt-1">
          Pick a leader and set your copy relationship. Lookup by address coming soon.
        </p>
      </div>

      <section className="rounded-xl border border-[#262626] bg-[#141414] p-5 space-y-4">
        <label htmlFor="leader-address" className="block text-[#a3a3a3] text-xs font-medium">Leader wallet (optional)</label>
        <input
          id="leader-address"
          type="text"
          placeholder="0x..."
          value={leaderAddressInput}
          onChange={(e) => setLeaderAddressInput(e.target.value)}
          className="w-full h-11 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm font-mono placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040]"
        />
      </section>

      <RelationshipSetup
        sessionKeyId={sessionKey?.session_key_id}
        sessionKeyAuthorized={isAuthorized}
        onRelationshipCreated={handleRelationshipCreated}
        onRelationshipActivated={handleRelationshipActivated}
        onCreateSessionKey={handleCreateSessionKey}
      />

      {sessionKey && (
        <SessionKeyManager
          initialSessionKey={sessionKey}
          onSessionKeyAuthorized={() => setIsAuthorized(true)}
        />
      )}
    </div>
  );
}
