CREATE TABLE IF NOT EXISTS quote_log (
    id BIGSERIAL PRIMARY KEY,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    token_in TEXT NOT NULL,
    token_out TEXT NOT NULL,
    amount_in TEXT NOT NULL,
    amount_out TEXT NOT NULL,
    price_impact_bps INTEGER NOT NULL,
    gas_estimate BIGINT NOT NULL,
    status TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_quote_log_created_at ON quote_log (created_at DESC);
