-- Migration 99: Seed the default locale
--
-- rev.fluent_message_locales was only ever filled by Fluent ingest, so a
-- database where no guide has carried `en` Fluent text has no `en` row. Guide
-- embeddings fall back to `en` for the inline blocks of a guide that references
-- no Fluent text, and `en` is the default locale of every search; without the
-- row those blocks get no locale and are never found.
INSERT INTO rev.fluent_message_locales (tag)
VALUES ('en')
ON CONFLICT (tag) DO NOTHING;
