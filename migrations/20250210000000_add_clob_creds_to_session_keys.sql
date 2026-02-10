-- Add CLOB API credentials to session_keys table.
-- Each session key derives its own Polymarket CLOB API credentials
-- so it can trade independently (always-on offline trading).

ALTER TABLE session_keys
ADD COLUMN IF NOT EXISTS clob_api_key text,
ADD COLUMN IF NOT EXISTS clob_api_secret text,
ADD COLUMN IF NOT EXISTS clob_api_passphrase text;

COMMENT ON COLUMN session_keys.clob_api_key IS 'Polymarket CLOB API key derived from this session key address';
COMMENT ON COLUMN session_keys.clob_api_secret IS 'Polymarket CLOB API secret (base64) derived from this session key address';
COMMENT ON COLUMN session_keys.clob_api_passphrase IS 'Polymarket CLOB API passphrase derived from this session key address';
