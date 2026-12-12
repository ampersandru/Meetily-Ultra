ALTER TABLE embedding_chunks ADD COLUMN source_id TEXT;
-- Previously this flag described probed server capability, not user opt-in.
UPDATE embedding_settings SET image_embeddings_enabled=0;
