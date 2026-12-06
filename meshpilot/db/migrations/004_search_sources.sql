CREATE TABLE IF NOT EXISTS message_sources (
    message_id   TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    source_index INTEGER NOT NULL,
    title        TEXT NOT NULL,
    url          TEXT NOT NULL,
    snippet      TEXT NOT NULL,
    PRIMARY KEY (message_id, source_index)
);

CREATE INDEX IF NOT EXISTS idx_message_sources_message_id ON message_sources(message_id);
