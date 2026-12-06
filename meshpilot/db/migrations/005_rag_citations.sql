ALTER TABLE message_sources ADD COLUMN source_kind TEXT NOT NULL DEFAULT 'web';
ALTER TABLE message_sources ADD COLUMN document_id TEXT REFERENCES documents(id) ON DELETE CASCADE;
ALTER TABLE message_sources ADD COLUMN chunk_index INTEGER;

CREATE INDEX IF NOT EXISTS idx_message_sources_document_id ON message_sources(document_id);
