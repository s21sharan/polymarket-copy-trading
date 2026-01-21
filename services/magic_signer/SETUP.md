# Magic SDK Setup Guide

## Step 1: Get Magic API Keys

1. **Sign up for Magic Link:**
   - Go to https://magic.link
   - Create an account or sign in

2. **Create a new application:**
   - Go to Dashboard → Applications
   - Click "Create Application"
   - Name it (e.g., "Polymarket Copy Trading")
   - Select "Polygon" as the network

3. **Get your API keys:**
   - **Publishable Key** (starts with `pk_`): Use this for frontend and signing service
   - **Secret Key** (starts with `sk_`): Use this for backend token validation (optional but recommended)

## Step 2: Configure Environment Variables

Create a `.env` file in `services/magic_signer/`:

```bash
# Magic API Keys
MAGIC_API_KEY=pk_live_XXXXXXXXXXXXXXXX  # Publishable key (required)
MAGIC_SECRET_KEY=sk_live_XXXXXXXXXXXXXXXX  # Secret key (optional, for token validation)

# Polygon RPC
POLYGON_RPC_URL=https://polygon-rpc.com  # Or your Alchemy/Infura URL

# Service Port
PORT=3001
```

**Important:**
- Use the **publishable key** (`pk_`) for `MAGIC_API_KEY`
- The secret key is optional but recommended for validating DID tokens
- Never commit these keys to git!

## Step 3: Install Dependencies

```bash
cd services/magic_signer
npm install
```

## Step 4: Understanding Magic Authentication

### Frontend Flow (User Login)
1. User connects with Magic Link via frontend
2. Frontend gets a DID token: `const didToken = await magic.user.getIdToken()`
3. Frontend can sign orders directly OR send DID token to backend

### Backend Flow (Signing Service)
The signing service has two options:

#### Option A: Direct RPC Signing (Current Implementation)
- Uses Magic SDK's RPC provider
- Requires Magic SDK to be "authenticated" (challenging for backend-only)
- May need DID token passed from frontend

#### Option B: Remote Signing via Frontend (Recommended)
- Frontend signs orders using Magic SDK directly
- Backend just submits pre-signed orders
- Simpler but requires frontend to be involved

## Step 5: Testing the Setup

### Test 1: Health Check
```bash
curl http://localhost:3001/health
# Should return: {"status":"ok","service":"magic-signer"}
```

### Test 2: Signing (Will fail without authentication)
```bash
curl -X POST http://localhost:3001/sign \
  -H "Content-Type: application/json" \
  -d '{
    "typedData": {
      "domain": {"name": "Test", "version": "1", "chainId": 137},
      "types": {},
      "message": {}
    },
    "magicEoaAddress": "0x..."
  }'
```

**Expected:** This will likely fail with authentication error until you:
- Pass a valid DID token from frontend, OR
- Use a different signing approach

## Step 6: Integration with Frontend

The frontend should:
1. Connect with Magic Link
2. Get DID token: `const didToken = await magic.user.getIdToken()`
3. When creating Magic session, include DID token in the request
4. Store DID token (encrypted) in database for backend use

## Troubleshooting

### Error: "Magic SDK requires user authentication"
**Solution:** You need to either:
- Pass a DID token from the frontend
- Use Magic's Admin SDK to validate tokens
- Sign orders on the frontend instead

### Error: "Invalid API key"
**Solution:** 
- Make sure you're using the publishable key (`pk_`) not secret key
- Check the key is correct in your `.env` file
- Verify the key in Magic dashboard

### Error: "Failed to sign typed data"
**Solution:**
- Magic SDK needs to be authenticated to sign
- Try passing a DID token from frontend
- Consider signing on frontend instead

## Next Steps

1. ✅ Get Magic API keys
2. ✅ Configure `.env` file
3. ✅ Install dependencies
4. ⚠️ Test signing (may need DID token)
5. ⚠️ Integrate with frontend to get DID tokens
6. ⚠️ Store DID tokens in database for backend use

## Alternative: Sign on Frontend

If backend signing is too complex, consider:
- Frontend signs orders using Magic SDK directly
- Backend just submits pre-signed orders
- Simpler architecture, matches magic-safe-builder-example pattern
