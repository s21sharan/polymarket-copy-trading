/** @type {import('next').NextConfig} */
const nextConfig = {
  reactStrictMode: true,
  swcMinify: true,
  
  // Optimize package imports to reduce bundle size and compilation time
  experimental: {
    optimizePackageImports: [
      '@polymarket/clob-client',
      '@polymarket/builder-relayer-client',
      '@polymarket/builder-signing-sdk',
      'ethers',
      'viem',
      '@tanstack/react-query',
    ],
  },
  
  // Disable source maps in development for faster compilation
  productionBrowserSourceMaps: false,
  
  // Optimize images
  images: {
    unoptimized: true, // Disable image optimization in dev for speed
  },
  
  // TypeScript configuration
  typescript: {
    ignoreBuildErrors: false,
  },
  
  // ESLint configuration
  eslint: {
    ignoreDuringBuilds: false,
  },
};

export default nextConfig;
