# Starting the API Service

The API service must be running for the frontend to work.

## Quick Start

```bash
# Make sure you're in the project root
cd /Users/hmac/Workspace/polymarket-copy-trading

# Start the API service (defaults to port 3000)
cargo run -p api

# Or specify a custom port
API_PORT=3001 cargo run -p api
```

## Verify it's running

```bash
# Check health endpoint
curl http://localhost:3001/health

# Should return: {"status":"ok"}
```

## Environment Variables

Make sure your `.env` file has:
- `DATABASE_URL` - Postgres connection string
- `API_PORT` (optional) - Defaults to 3000

## Common Issues

### Port already in use
If port 3001 is already in use, either:
1. Stop the other service using that port
2. Use a different port: `API_PORT=3002 cargo run -p api`
3. Update `frontend/.env.local` to match: `NEXT_PUBLIC_API_URL=http://localhost:3002`

### Frontend can't connect
1. Make sure API service is running
2. Check `frontend/.env.local` has: `NEXT_PUBLIC_API_URL=http://localhost:3001`
3. Restart the Next.js dev server after changing env vars
