-- Tokens may be scoped to `analytics`, the site's visitor analytics (owners
-- only, as the role decides).
ALTER TABLE api_token DROP CONSTRAINT IF EXISTS api_token_scopes_check;
ALTER TABLE api_token ADD CONSTRAINT api_token_scopes_check CHECK (
    scopes <@ ARRAY['posts', 'assets', 'links', 'projects', 'experience', 'cache', 'chat', 'secrets', 'analytics']
);
