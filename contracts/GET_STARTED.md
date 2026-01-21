# Get Started: SessionKeyModule Deployment

## What You're Deploying

A **Safe module** that enables session key authorization for copy trading. This is a **one-time deployment** that works for all Safe wallets.

## How Often to Redeploy?

### Short Answer: **Almost Never**

The module is a **singleton contract** - deploy once, use forever. You only redeploy if:
- Found a critical bug (rare)
- Adding new features (as needed)
- Implementing upgradeable pattern (one-time)

**When you DON'T need to redeploy:**
- ✅ New users join → Just enable module on their Safe
- ✅ New session keys → Module handles unlimited keys
- ✅ Keys expire → Module checks expiry automatically
- ✅ Keys revoked → Module handles revocation

**Bottom line:** Deploy once, use for years. Only redeploy if you find bugs or need new features.

## Prerequisites

- Node.js 18+ and npm
- Wallet with MATIC for gas fees
- Polygon RPC URL (Alchemy/Infura or public)
- Safe wallet(s) ready to use

## Step-by-Step Deployment

### Step 1: Install Dependencies

```bash
cd contracts
npm install
```

**Note:** The `.npmrc` file is configured to use `legacy-peer-deps` automatically. This is needed because `@safe-global/safe-contracts` requires ethers v5, while Hardhat Toolbox v4 uses ethers v6. The flag allows npm to install both versions safely.

**Node.js Version:** Hardhat works best with Node.js 18 or 20. If you're using Node.js 23, you may see warnings but it should still work.

This installs Hardhat, Safe contracts, and all required tooling.

### Step 2: Set Up Environment

Create `.env` file in the `contracts/` directory:

```bash
# Your wallet private key (for deployment)
PRIVATE_KEY=your_private_key_here

# Polygon RPC URLs
POLYGON_RPC_URL=https://polygon-rpc.com
# Or use Alchemy: https://polygon-mainnet.g.alchemy.com/v2/YOUR_KEY
# Or use Infura: https://polygon-mainnet.infura.io/v3/YOUR_KEY

# Amoy Testnet RPC URL (REQUIRED - get a free API key)
# Most public endpoints now require API keys. Get one from:
# - Alchemy: https://www.alchemy.com/ (recommended, free tier)
# - Infura: https://infura.io/ (free tier)
#
# Option 1: Alchemy (recommended)
POLYGON_AMOY_RPC_URL=https://polygon-amoy.g.alchemy.com/v2/YOUR_ALCHEMY_API_KEY
# Option 2: Infura
# POLYGON_AMOY_RPC_URL=https://polygon-amoy.infura.io/v3/YOUR_INFURA_PROJECT_ID
# Option 3: Official Polygon (may have DNS issues, try if others fail)
# POLYGON_AMOY_RPC_URL=https://rpc-amoy.polygon.technology

# Optional: For contract verification on Polygonscan
POLYGONSCAN_API_KEY=your_polygonscan_api_key
```

**Security Note:** Never commit `.env` to git!

#### Getting a Private Key

**For Testing (Recommended):**

1. **Generate a new test wallet** using Node.js:
   ```bash
   node -e "console.log(require('crypto').randomBytes(32).toString('hex'))"
   ```
   This generates a random 64-character hex string (your private key).

2. **Get the corresponding address** (to receive testnet tokens):
   ```bash
   node -e "const { ethers } = require('ethers'); const wallet = new ethers.Wallet('YOUR_PRIVATE_KEY_HERE'); console.log('Address:', wallet.address);"
   ```

3. **Get testnet tokens** from the Amoy faucet:
   - Visit: https://faucet.polygon.technology/
   - Select "Amoy" network
   - Paste your address and request tokens

**From Existing Wallet (MetaMask, etc.):**

⚠️ **Security Warning:** Only do this with a test wallet, never your main wallet!

1. Open MetaMask
2. Click the account menu (top right)
3. Click "Account Details"
4. Click "Show Private Key"
5. Enter your password
6. Copy the private key (it will start with `0x`)

**Best Practice:** Create a dedicated test wallet for contract deployment. Never use a wallet with real funds for testing.

### Step 3: Compile the Contract

```bash
npm run compile
```

**Expected output:**
```
Compiled 1 Solidity file successfully
```

### Step 4: Deploy to Polygon

**Test on Amoy testnet first:**

```bash
npm run deploy:polygon-testnet
```

**If successful, deploy to mainnet:**

```bash
npm run deploy:polygon
```

**Expected output:**
```
Deploying contracts with account: 0xYourAddress...
Account balance: 1000000000000000000 (1 MATIC)
SessionKeyModule deployed to: 0xModuleAddress...

Next steps:
1. Enable this module on your Safe wallets
2. Set environment variable: SMART_WALLET_CONTRACT_ADDRESS=0xModuleAddress
3. Update frontend to use module address for authorization
```

**⚠️ Save the module address!** You'll need it for the next steps.

### Step 5: Enable Module on Safe Wallets

For each Safe wallet that needs session key support, enable the module.

**Option A: Using the Script**

```bash
SAFE_ADDRESS=0xYourSafeAddress \
MODULE_ADDRESS=0xYourModuleAddress \
npx hardhat run enable-module.js --network polygon
```

**Option B: Using Safe UI (Recommended for Magic Safe)**

1. Go to https://app.safe.global
2. Connect your Safe wallet
3. Navigate to Settings → Modules
4. Click "Add Module"
5. Enter the module address
6. Confirm the transaction

**Option C: Using Safe SDK**

```javascript
const Safe = require("@safe-global/safe-core-sdk").default;
const EthersAdapter = require("@safe-global/safe-ethers-lib").EthersAdapter;

const ethAdapter = new EthersAdapter({ ethers, signerOrProvider: signer });
const safeSdk = await Safe.init({ ethAdapter, safeAddress });
const safeTransaction = await safeSdk.createEnableModuleTx(moduleAddress);
const txResponse = await safeSdk.executeTransaction(safeTransaction);
await txResponse.transactionResponse?.wait();
```

### Step 6: Update Backend Environment

Add to your backend `.env` file:

```bash
# Session Key Module address (from Step 4)
SMART_WALLET_CONTRACT_ADDRESS=0xYourModuleAddress

# Polygon RPC (if not already set)
POLYGON_RPC_URL=https://polygon-rpc.com
```

**Restart your backend service.**

### Step 7: Update Frontend Environment

Add to your frontend `.env.local` file:

```bash
# Session Key Module address (from Step 4)
NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS=0xYourModuleAddress
```

Or if you prefer the generic name:

```bash
NEXT_PUBLIC_SMART_WALLET_CONTRACT_ADDRESS=0xYourModuleAddress
```

**Restart your frontend dev server.**

### Step 8: Test the Integration

1. **Open your frontend app**
2. **Connect with Magic Link**
3. **Initialize trading session** (deploys Safe, gets credentials)
4. **Create a session key** (generates keypair)
5. **Authorize it on-chain** (calls module)
6. **Create a relationship** (select leader, set risk limits)
7. **Activate relationship** (backend verifies on-chain)

## Deployment Checklist

Use this to track your progress:

- [ ] Node.js 18+ installed
- [ ] Wallet with MATIC for gas fees
- [ ] Polygon RPC URL configured
- [ ] `cd contracts && npm install`
- [ ] Created `.env` file with `PRIVATE_KEY` and `POLYGON_RPC_URL`
- [ ] `npm run compile` (no errors)
- [ ] `npm run deploy:polygon-testnet` (test first)
- [ ] `npm run deploy:polygon` (mainnet)
- [ ] Saved module address: `0x_________________`
- [ ] Module enabled on Safe wallet(s)
- [ ] Backend `.env` updated with `SMART_WALLET_CONTRACT_ADDRESS`
- [ ] Frontend `.env.local` updated with `NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS`
- [ ] Services restarted
- [ ] Frontend: Create session key works
- [ ] Frontend: Authorize session key works
- [ ] Backend: Relationship activation verifies on-chain
- [ ] End-to-end flow works

## Troubleshooting

### "Cannot find module '@safe-global/safe-contracts'"
→ Run `npm install` again in the `contracts/` directory

### "Insufficient funds"
→ Add MATIC to your deployment wallet
→ Check gas prices: https://polygonscan.com/gastracker

### "Module not enabled on Safe"
→ Run Step 5 to enable the module
→ Verify with: `await safe.isModuleEnabled(moduleAddress)`

### "Compilation error"
→ Check Solidity version is 0.8.20
→ Verify Safe contracts are installed: `npm list @safe-global/safe-contracts`

### "Transaction reverted"
→ Check module is enabled on Safe
→ Verify expiry is in the future
→ Check Safe has enough gas
→ Ensure signer is Safe owner (for Magic Safe, use Magic EOA)

### "GS013: Signer is not a Safe owner"
→ For Magic Safe, you need to sign from the Magic EOA
→ Use Safe UI (https://app.safe.global) instead of direct contract calls

## Architecture

```
┌─────────────────┐
│ SessionKeyModule │ ← Deploy ONCE (singleton, permanent)
└────────┬─────────┘
         │
         ├─→ Safe Wallet 1 (enable module - one-time per Safe)
         ├─→ Safe Wallet 2 (enable module - one-time per Safe)
         ├─→ Safe Wallet 3 (enable module - one-time per Safe)
         └─→ ... (unlimited Safes can use the same module)
```

**Key Points:**
- One module deployment serves all Safe wallets
- Each Safe just needs the module enabled (one-time per Safe)
- Unlimited session keys per Safe
- No maintenance required after setup

## After Deployment

1. ✅ **Module deployed** - Permanent, reusable for all Safes
2. ✅ **Enable on Safes** - One-time per Safe wallet
3. ✅ **Create session keys** - Unlimited per Safe
4. ✅ **Authorize keys** - On-chain authorization
5. ✅ **Trading enabled** - Backend verifies automatically

## What's Next?

After successful deployment:
- Module is deployed (one-time, permanent)
- Enable on each Safe as users join (one-time per Safe)
- Session keys work automatically
- No redeployment needed!

## Need More Details?

See `REFERENCE.md` for:
- Technical architecture details
- Contract interface specifications
- Advanced usage patterns
- Security considerations
- Integration details
