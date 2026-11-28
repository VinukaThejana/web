-- When a post was last changed: set on insert (default) and on every edit.
-- Existing posts are backfilled with their publish date (`date`, Unix seconds).
ALTER TABLE post ADD COLUMN updated_at TIMESTAMPTZ;
UPDATE post SET updated_at = to_timestamp(date);
ALTER TABLE post
    ALTER COLUMN updated_at SET DEFAULT now(),
    ALTER COLUMN updated_at SET NOT NULL;
