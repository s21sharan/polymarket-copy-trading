-- Add encrypted private key column to session_keys table
-- This enables real EIP-712 signing for orders

ALTER TABLE session_keys
ADD COLUMN IF NOT EXISTS private_key_encrypted text;

-- Add comment
COMMENT ON COLUMN session_keys.private_key_encrypted IS 'Encrypted private key for EIP-712 signing (AES-256-GCM encrypted)';

