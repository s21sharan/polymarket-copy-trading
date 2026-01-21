/**
 * Script to enable SessionKeyModule on a Safe wallet
 * 
 * Usage:
 *   npx hardhat run enable-module.js --network polygon
 * 
 * Set these environment variables:
 *   SAFE_ADDRESS=0xYourSafeAddress
 *   MODULE_ADDRESS=0xYourModuleAddress
 */

const { ethers } = require("hardhat");

// Safe contract ABI (minimal - just what we need)
const SAFE_ABI = [
  "function enableModule(address module) external",
  "function isModuleEnabled(address module) external view returns (bool)",
  "function getModules() external view returns (address[] memory)",
];

async function main() {
  const [signer] = await ethers.getSigners();
  console.log("Using account:", signer.address);
  const balance = await ethers.provider.getBalance(signer.address);
  console.log("Account balance:", ethers.formatEther(balance), "MATIC");

  const safeAddress = process.env.SAFE_ADDRESS;
  const moduleAddress = process.env.MODULE_ADDRESS;

  if (!safeAddress || !moduleAddress) {
    console.error("Error: Set SAFE_ADDRESS and MODULE_ADDRESS environment variables");
    console.error("Example:");
    console.error("  SAFE_ADDRESS=0x... MODULE_ADDRESS=0x... npx hardhat run enable-module.js --network polygon");
    process.exit(1);
  }

  console.log("\nSafe address:", safeAddress);
  console.log("Module address:", moduleAddress);

  const safe = new ethers.Contract(safeAddress, SAFE_ABI, signer);

  // Check if already enabled
  const isEnabled = await safe.isModuleEnabled(moduleAddress);
  if (isEnabled) {
    console.log("\n✅ Module is already enabled on this Safe!");
    return;
  }

  console.log("\n⚠️  Module is not enabled. Enabling now...");

  // Check if signer is Safe owner
  // Note: For Magic Safe, the Magic EOA is the owner
  // This script assumes the signer is a Safe owner
  // If not, you'll need to use Safe SDK to create a multisig transaction

  try {
    const tx = await safe.enableModule(moduleAddress);
    console.log("Transaction sent:", tx.hash);
    console.log("Waiting for confirmation...");
    
    await tx.wait();
    console.log("\n✅ Module enabled successfully!");
    
    // Verify
    const nowEnabled = await safe.isModuleEnabled(moduleAddress);
    if (nowEnabled) {
      console.log("✅ Verification: Module is now enabled");
    } else {
      console.log("❌ Verification failed: Module still not enabled");
    }
  } catch (error) {
    if (error.message.includes("GS013")) {
      console.error("\n❌ Error: Signer is not a Safe owner");
      console.error("For Magic Safe, you need to sign from the Magic EOA");
      console.error("Use Safe SDK or Safe UI instead:");
      console.error("  https://app.safe.global");
    } else {
      console.error("\n❌ Error:", error.message);
    }
    process.exit(1);
  }
}

main()
  .then(() => process.exit(0))
  .catch((error) => {
    console.error(error);
    process.exit(1);
  });
