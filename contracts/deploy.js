/**
 * Deployment script for SessionKeyModule
 * 
 * Usage:
 *   npx hardhat run deploy.js --network polygon
 * 
 * Set environment variables:
 *   PRIVATE_KEY=your_private_key
 *   POLYGON_RPC_URL=https://polygon-rpc.com
 */

const { ethers } = require("hardhat");

async function main() {
  const signers = await ethers.getSigners();
  if (signers.length === 0) {
    throw new Error(
      "No signers found. Make sure PRIVATE_KEY is set in your .env file.\n" +
      "Create a .env file in the contracts/ directory with:\n" +
      "PRIVATE_KEY=your_private_key_here"
    );
  }
  const [deployer] = signers;
  console.log("Deploying contracts with account:", deployer.address);
  
  const balance = await ethers.provider.getBalance(deployer.address);
  console.log("Account balance:", ethers.formatEther(balance), "MATIC");

  // Deploy SessionKeyModule
  const SessionKeyModule = await ethers.getContractFactory("SessionKeyModule");
  const module = await SessionKeyModule.deploy();
  await module.waitForDeployment();

  const moduleAddress = await module.getAddress();
  console.log("SessionKeyModule deployed to:", moduleAddress);
  console.log("\nNext steps:");
  console.log("1. Enable this module on your Safe wallets:");
  console.log(`   await safe.enableModule("${moduleAddress}")`);
  console.log("\n2. Set environment variable:");
  console.log(`   SMART_WALLET_CONTRACT_ADDRESS=${moduleAddress}`);
  console.log("\n3. Update frontend to use module address for authorization");
}

main()
  .then(() => process.exit(0))
  .catch((error) => {
    console.error(error);
    process.exit(1);
  });
