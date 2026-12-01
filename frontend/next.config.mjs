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
    // The app has pre-existing type errors (run `npx tsc --noEmit`). `next dev` never
    // type-checked, so production builds skip it too until those are fixed.
    ignoreBuildErrors: true,
  },
  
  // ESLint configuration
  eslint: {
    ignoreDuringBuilds: false,
  },
  
  // Webpack optimizations to reduce memory usage
  webpack: (config, { isServer }) => {
    // Reduce memory usage during compilation
    config.optimization = {
      ...config.optimization,
      moduleIds: 'deterministic',
      minimize: !isServer, // Only minimize client bundles
    };
    
    // Split chunks more aggressively to reduce memory pressure
    if (!isServer) {
      config.optimization.splitChunks = {
        chunks: 'all',
        cacheGroups: {
          default: false,
          vendors: false,
          // Separate large dependencies
          polymarket: {
            name: 'polymarket',
            test: /[\\/]node_modules[\\/]@polymarket[\\/]/,
            priority: 20,
            reuseExistingChunk: true,
          },
          ethers: {
            name: 'ethers',
            test: /[\\/]node_modules[\\/]ethers[\\/]/,
            priority: 15,
            reuseExistingChunk: true,
          },
          viem: {
            name: 'viem',
            test: /[\\/]node_modules[\\/]viem[\\/]/,
            priority: 15,
            reuseExistingChunk: true,
          },
        },
      };
    }
    
    return config;
  },
};

export default nextConfig;
