# Magic Signer Service

Node.js microservice for signing EIP-712 orders using Magic SDK.

## Overview

This service provides an HTTP endpoint that signs EIP-712 typed data using Magic SDK's embedded wallet functionality. It's called by the Rust order router service to sign orders before submitting them to Polymarket CLOB.

## Setup

1. Install dependencies:
```bash
npm install
```

2. Copy `.env.example` to `.env` and configure:
```bash
cp .env.example .env
```

3. Set environment variables:
- `MAGIC_API_KEY` - Your Magic Link API key (required)
- `POLYGON_RPC_URL` - Polygon RPC endpoint (optional, defaults to https://polygon-rpc.com)
- `PORT` - Service port (optional, defaults to 3001)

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
  "magicEoaAddress": "0x..."
}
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

## Limitations

- Currently uses a single Magic instance (may need per-user instances in production)
- Requires Magic API key with appropriate permissions
- Magic SDK authentication may need additional handling for backend use
