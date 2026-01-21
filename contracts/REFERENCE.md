# SessionKeyModule Technical Reference

## Overview

The `SessionKeyModule` is a Gnosis Safe module that implements the `ISmartWallet` interface for session key authorization. It enables Safe wallets to authorize session keys with policy-based restrictions and expiry timestamps.

## Contract Interface

The module implements the `ISmartWallet` interface required by the backend's `OnChainVerifier`:

```solidity
interface ISmartWallet {
    function isAuthorized(address sessionKey) external view returns (bool);
    function getSessionKeyPolicy(address sessionKey) external view returns (bytes32);
    function getSessionKeyExpiry(address sessionKey) external view returns (uint256);
}
```

## Architecture

```
┌─────────────┐
│ Gnosis Safe │
│   Wallet    │
└──────┬──────┘
       │ enabled
       ▼
┌──────────────────┐
│ SessionKeyModule │ ◄─── Implements ISmartWallet
└──────────────────┘
       │
       ├─── authorizeSessionKey(sessionKey, policyHash, expiry)
       ├─── isAuthorized(safe, sessionKey) → bool
       ├─── getSessionKeyPolicy(safe, sessionKey) → bytes32
       └─── getSessionKeyExpiry(safe, sessionKey) → uint256
```

## Contract Functions

### authorizeSessionKey

Authorizes a session key for the calling Safe.

```solidity
function authorizeSessionKey(
    address sessionKey,
    bytes32 policyHash,
    uint256 expiry
) external
```

**Parameters:**
- `sessionKey`: The session key address to authorize
- `policyHash`: SHA-256 hash of the policy JSON (bytes32)
- `expiry`: Unix timestamp when the key expires

**Requirements:**
- Module must be enabled on the Safe
- Expiry must be in the future
- Session key address cannot be zero

**Events:**
- `SessionKeyAuthorized(safe, sessionKey, policyHash, expiry)`

### revokeSessionKey

Revokes an authorized session key.

```solidity
function revokeSessionKey(address sessionKey) external
```

**Requirements:**
- Module must be enabled on the Safe
- Session key must be authorized

**Events:**
- `SessionKeyRevoked(safe, sessionKey)`

### isAuthorized

Checks if a session key is authorized and valid.

```solidity
function isAuthorized(address safe, address sessionKey) external view returns (bool)
```

**Returns:** `true` if:
- Session key is authorized
- Not revoked
- Not expired

### getSessionKeyPolicy

Gets the policy hash for a session key.

```solidity
function getSessionKeyPolicy(address safe, address sessionKey) external view returns (bytes32)
```

**Returns:** Policy hash (bytes32) or `0x0` if not authorized

### getSessionKeyExpiry

Gets the expiry timestamp for a session key.

```solidity
function getSessionKeyExpiry(address safe, address sessionKey) external view returns (uint256)
```

**Returns:** Expiry timestamp (uint256) or `0` if not authorized

## Policy Hash Computation

The policy hash is computed as:

```
SHA-256(JSON.stringify(policy)) → 0x + lowercase hex
```

**Example Policy:**
```json
{
  "max_per_market_usdc": 100,
  "max_total_exposure_usdc": 1000,
  "max_daily_loss_usdc": 50,
  "allowed_operations": ["trade"],
  "expiry_days": 7
}
```

**Important:** Policy hash must match exactly (case-sensitive hex comparison).

## Integration with Backend

The backend's `OnChainVerifier` calls the module directly:

```rust
// Backend verifies session key authorization
let contract = ISmartWallet::new(module_address, provider);
let is_authorized = contract.isAuthorized(session_key_address).call().await?;
let policy_hash = contract.getSessionKeyPolicy(session_key_address).call().await?;
```

Set `SMART_WALLET_CONTRACT_ADDRESS` environment variable to the module address.

## Integration with Frontend

The frontend calls the module to authorize session keys:

```typescript
const module = new Contract(moduleAddress, moduleABI, signer);
await module.authorizeSessionKey(sessionKeyAddress, policyHash, expiryTimestamp);
```

Set `NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS` environment variable to the module address.

## Security Considerations

### Module Enablement

The module must be enabled on the Safe before use. Without enablement:
- `authorizeSessionKey` will revert
- The Safe cannot use session keys

### Policy Hash Validation

- Backend validates policy hash matches on-chain
- Frontend must compute hash same way as backend
- Case-sensitive hex comparison

### Expiry Enforcement

- On-chain: `block.timestamp >= expiry` → key invalid
- Backend: Also checks database expiry
- Expired keys are automatically invalid

### Revocation

- Users can revoke keys at any time
- Revocation is immediate and permanent
- Revoked keys cannot be re-authorized (must create new key)

### Replay Protection

- Safe nonce prevents replay attacks
- Each authorization is a unique transaction

## Deployment Details

### Network Support

- Polygon Mainnet (chainId: 137)
- Polygon Mumbai Testnet (chainId: 80001)

### Gas Costs

Estimated gas costs (approximate):
- Deploy module: ~1,500,000 gas
- Enable module on Safe: ~50,000 gas
- Authorize session key: ~100,000 gas
- Revoke session key: ~50,000 gas

### Contract Size

The compiled contract is optimized for size (200 runs) to stay under the 24KB limit.

## Testing

### Test Scenarios

1. **Deploy module** - Verify deployment succeeds
2. **Enable on Safe** - Verify module can be enabled
3. **Authorize key** - Verify authorization works
4. **Check authorization** - Verify `isAuthorized` returns true
5. **Test expiry** - Verify expired keys return false
6. **Test revocation** - Verify revoked keys return false
7. **Policy hash** - Verify policy hash matches

### Test Commands

```bash
# Compile
npm run compile

# Deploy to testnet
npm run deploy:polygon-testnet

# Verify on Polygonscan
npx hardhat verify --network polygonMumbai 0xModuleAddress
```

## Migration Strategy

If you need to deploy a new version:

### Option 1: Parallel Deployment

1. Deploy new module
2. Keep old module active
3. New Safes use new module
4. Old Safes continue using old module
5. Gradually migrate users

### Option 2: Forced Migration

1. Deploy new module
2. Update backend/frontend to new address
3. Users must:
   - Enable new module on their Safe
   - Revoke old session keys
   - Create new session keys
   - Re-authorize

## Alternative Approaches

### Option 1: Direct Module Calls (Current)

- Module address stored in env
- Frontend/backend call module directly
- Simple and direct

### Option 2: Safe Proxy Pattern

Create a wrapper that makes Safe implement `ISmartWallet` directly:

```solidity
contract SafeSessionKeyProxy {
    SessionKeyModule public immutable module;
    
    function isAuthorized(address sessionKey) external view returns (bool) {
        return module.isAuthorized(msg.sender, sessionKey);
    }
}
```

### Option 3: Custom Safe Contract

Modify Gnosis Safe to include session key support natively.

**Pros:** No module needed  
**Cons:** Requires Safe fork, more complex

## Events

### SessionKeyAuthorized

```solidity
event SessionKeyAuthorized(
    address indexed safe,
    address indexed sessionKey,
    bytes32 policyHash,
    uint256 expiry
);
```

Emitted when a session key is authorized.

### SessionKeyRevoked

```solidity
event SessionKeyRevoked(
    address indexed safe,
    address indexed sessionKey
);
```

Emitted when a session key is revoked.

## Error Codes

- `"SessionKeyModule: Module not enabled on Safe"` - Module not enabled
- `"SessionKeyModule: Expiry must be in the future"` - Invalid expiry
- `"SessionKeyModule: Invalid session key address"` - Zero address
- `"SessionKeyModule: Session key not authorized"` - Key not found

## Network Addresses

After deployment, save these addresses:

- **Module Address**: The deployed `SessionKeyModule` contract
- **Deployment TX**: Transaction hash for verification
- **Network**: Polygon mainnet or testnet

## Best Practices

1. **Test on testnet first** - Always test before mainnet
2. **Document deployment** - Save addresses and transaction hashes
3. **Monitor events** - Watch for `SessionKeyAuthorized` and `SessionKeyRevoked`
4. **Version tracking** - Tag git commits with version numbers
5. **Security audit** - Consider audit before mainnet deployment
