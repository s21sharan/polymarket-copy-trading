"use client";

// This file exists to ensure Providers is only loaded as a client component
// and doesn't get processed during server-side compilation
import Providers from "../providers";

export default Providers;
