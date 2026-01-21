# Magic Signer Service

Node.js microservice for signing EIP-712 orders using Magic SDK.

## Overview

This service provides an HTTP endpoint that signs EIP-712 typed data using Magic SDK's embedded wallet functionality. It's called by the Rust order router service to sign orders before submitting them to Polymarket CLOB.

## Setup

### Step 1: Get Magic API Keys

1. Sign up at https://magic.link
2. Create a new application in the dashboard
3. Select "Polygon" as the network
4. Copy your API keys:
   - **Publishable Key** (starts with `pk_`) → Use for `MAGIC_API_KEY`
   - **Secret Key** (starts with `sk_`) → Use for `MAGIC_SECRET_KEY` (optional)

### Step 2: Install Dependencies

```bash
npm install
```

### Step 3: Configure Environment

Create a `.env` file:

```bash
# Magic API Keys (get from https://magic.link dashboard)
MAGIC_API_KEY=pk_live_XXXXXXXXXXXXXXXX  # Publishable key (required)
MAGIC_SECRET_KEY=sk_live_XXXXXXXXXXXXXXXX  # Secret key (optional, for token validation)

# Polygon RPC URL (optional, defaults to https://polygon-rpc.com)
POLYGON_RPC_URL=https://polygon-rpc.com

# Service port (optional, defaults to 3001)
PORT=3001
```

**Important:** Never commit `.env` file to git!

## Development

```bash
# Build TypeScript
npm run build

# Run in development mode
npm run dev

# Run production build
npm start
```

## API

### POST /sign

Signs EIP-712 typed data using Magic SDK.

**Request:**
```json
{
  "typedData": {
    "domain": {
      "name": "Polymarket CTF Exchange",
      "version": "1",
      "chainId": 137,
      "verifyingContract": "0x..."
    },
    "types": {
      "Order": [...]
    },
    "message": {
      "maker": "0x...",
      "taker": "0x...",
      ...
    }
  },
  "magicEoaAddress": "0x...",
  "didToken": "optional-did-token-from-frontend"
}
```

**Note:** `didToken` is optional but recommended for backend authentication. Get it from frontend:
```typescript
const didToken = await magic.user.getIdToken();
```

**Response:**
```json
{
  "signature": "0x...",
  "signerAddress": "0x..."
}
```

**Error Response:**
```json
{
  "error": "Error message",
  "message": "Detailed error message"
}
```

### GET /health

Health check endpoint.

**Response:**
```json
{
  "status": "ok",
  "service": "magic-signer"
}
```

## Architecture Notes

- The service uses Magic SDK to create ethers signers
- Signers are cached per EOA address to improve performance
- Magic instances are cached to avoid re-initialization
- The service assumes Magic EOA addresses are already authenticated

## Authentication

Magic SDK requires user authentication to sign. For backend use, you have two options:

### Option 1: Pass DID Token (Recommended)
- Frontend gets DID token: `const didToken = await magic.user.getIdToken()`
- Pass `didToken` in the signing request
- Backend validates token using Admin SDK
- More secure, validates user identity

### Option 2: Direct RPC Signing
- Uses Magic SDK's RPC provider directly
- May require Magic SDK to be authenticated
- Simpler but may have authentication challenges

## Troubleshooting

### Error: "Magic SDK requires user authentication"
**Solution:** Pass a DID token from the frontend, or sign orders on the frontend instead.

### Error: "Invalid API key"
**Solution:** 
- Make sure you're using the publishable key (`pk_`) for `MAGIC_API_KEY`
- Verify the key in Magic dashboard

### Error: "Failed to sign typed data"
**Solution:**
- Magic SDK needs authentication to sign
- Try passing a DID token from frontend
- Consider signing on frontend instead (matches magic-safe-builder-example pattern)

## See Also

- `SETUP.md` - Detailed setup guide
- Magic Link Docs: https://docs.magic.link
