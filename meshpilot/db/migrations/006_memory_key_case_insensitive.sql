CREATE UNIQUE INDEX IF NOT EXISTS idx_memory_facts_key_nocase
    ON memory_facts(key COLLATE NOCASE);
