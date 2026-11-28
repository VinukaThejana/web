-- Drafts: only published posts appear on the public site (home, blog pages,
-- post pages, tags, feed, sitemap). Existing posts stay published.
ALTER TABLE post ADD COLUMN published BOOLEAN NOT NULL DEFAULT true;
