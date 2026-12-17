-- elec-craft schema v2 (SQLite dialect): schematic sheets, symbol instances, wires.

CREATE TABLE sheets (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    number INTEGER NOT NULL,
    title TEXT COLLATE BINARY NOT NULL,
    function_id BLOB,
    width_mm REAL NOT NULL,
    height_mm REAL NOT NULL,
    column_count INTEGER NOT NULL
);
CREATE INDEX ix_sheets_project ON sheets (project_id);

CREATE TABLE symbol_instances (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    sheet_id BLOB NOT NULL,
    device_id BLOB NOT NULL,
    symbol TEXT COLLATE BINARY NOT NULL,
    x REAL NOT NULL,
    y REAL NOT NULL,
    rotation INTEGER NOT NULL,
    role TEXT COLLATE BINARY NOT NULL,
    pin_map TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_symbol_instances_project ON symbol_instances (project_id);

CREATE TABLE wires (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    sheet_id BLOB NOT NULL,
    connection_id BLOB NOT NULL,
    from_end TEXT COLLATE BINARY NOT NULL,
    to_end TEXT COLLATE BINARY NOT NULL,
    vertices TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_wires_project ON wires (project_id);
