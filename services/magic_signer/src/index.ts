import express, { Request, Response } from "express";
import cors from "cors";
import { getConfig } from "./config";
import { signTypedData } from "./signer";

const app = express();
const config = getConfig();

// Middleware
app.use(cors());
app.use(express.json());

// Health check endpoint
app.get("/health", (req: Request, res: Response) => {
  res.json({ status: "ok", service: "magic-signer" });
});

// Signing endpoint
app.post("/sign", async (req: Request, res: Response) => {
  try {
    const { typedData, magicEoaAddress, didToken } = req.body;

    // Validate request
    if (!typedData) {
      return res.status(400).json({
        error: "typedData is required",
      });
    }

    if (!magicEoaAddress) {
      return res.status(400).json({
        error: "magicEoaAddress is required",
      });
    }

    if (!typedData.domain || !typedData.types || !typedData.message) {
      return res.status(400).json({
        error: "typedData must contain domain, types, and message",
      });
    }

    // Validate EOA address format
    if (!/^0x[a-fA-F0-9]{40}$/.test(magicEoaAddress)) {
      return res.status(400).json({
        error: "Invalid magicEoaAddress format",
      });
    }

    // Sign the typed data
    // Note: didToken is optional but recommended for backend authentication
    const signature = await signTypedData(
      config,
      magicEoaAddress,
      typedData,
      didToken
    );

    res.json({
      signature,
      signerAddress: magicEoaAddress,
    });
  } catch (error: any) {
    console.error("Error signing typed data:", error);
    res.status(500).json({
      error: "Failed to sign typed data",
      message: error.message,
    });
  }
});

// Start server
const port = config.port;
app.listen(port, () => {
  console.log(`Magic Signer service listening on port ${port}`);
  console.log(`Health check: http://localhost:${port}/health`);
  console.log(`Sign endpoint: POST http://localhost:${port}/sign`);
});
