-- Add Magic Safe authentication sessions

CREATE TABLE IF NOT EXISTS magic_sessions (
  id                      uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  follower_wallet_id      uuid NOT NULL REFERENCES wallets(id) ON DELETE CASCADE,
  magic_eoa_address       text NOT NULL,
  safe_proxy_address      text NOT NULL,
  clob_api_key            text NOT NULL,
  clob_api_secret         text NOT NULL,
  clob_api_passphrase     text NOT NULL,
  created_at              timestamptz NOT NULL DEFAULT now(),
  updated_at              timestamptz NOT NULL DEFAULT now(),
  revoked_at              timestamptz
);

CREATE INDEX IF NOT EXISTS magic_sessions_wallet_idx ON magic_sessions(follower_wallet_id);

ALTER TABLE copy_relationships
  ADD COLUMN IF NOT EXISTS magic_session_id uuid REFERENCES magic_sessions(id) ON DELETE SET NULL,
  ADD COLUMN IF NOT EXISTS auth_strategy text NOT NULL DEFAULT 'session_key';

CREATE INDEX IF NOT EXISTS copy_relationships_magic_session_idx
  ON copy_relationships(magic_session_id);
