-- API tokens, for scripts and agents (a CLI, MCP clients) calling the JSON
-- API as an admin user. A token may use a section only when both its user's
-- role and its `scopes` allow it, and never `users`. Only the SHA-256 of the
-- token is stored: it is shown once, when it is created. Revoking deletes the
-- row.
CREATE TABLE IF NOT EXISTS api_token (
    id SERIAL PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES admin_user (id),
    label VARCHAR(100) NOT NULL,
    token_hash BYTEA NOT NULL UNIQUE,
    scopes TEXT[] NOT NULL CHECK (
        scopes <@ ARRAY['posts', 'assets', 'links', 'projects', 'experience', 'cache', 'chat', 'secrets']
    ),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- NULL: the token does not expire.
    expires_at TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_api_token_user_id ON api_token (user_id);
