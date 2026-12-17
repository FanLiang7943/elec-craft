-- elec-craft schema v3 (SQLite dialect): project symbol definitions.

CREATE TABLE symbol_defs (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    name TEXT COLLATE BINARY NOT NULL,
    definition TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_symbol_defs_project ON symbol_defs (project_id);
