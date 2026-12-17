-- elec-craft schema v1 (SQLite dialect).
-- UUIDs are stored as 16-byte BLOBs; JSON columns are serialized by Rust.
-- Referential integrity is enforced by the domain model, not by the database.

CREATE TABLE projects (
    id BLOB NOT NULL PRIMARY KEY,
    rev INTEGER NOT NULL,
    code TEXT COLLATE BINARY NOT NULL UNIQUE,
    name TEXT COLLATE BINARY NOT NULL
);

CREATE TABLE structure_nodes (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    aspect TEXT COLLATE BINARY NOT NULL,
    code TEXT COLLATE BINARY NOT NULL,
    description TEXT COLLATE BINARY NOT NULL,
    parent_id BLOB
);
CREATE INDEX ix_structure_nodes_project ON structure_nodes (project_id);

CREATE TABLE articles (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    part_number TEXT COLLATE BINARY NOT NULL,
    manufacturer TEXT COLLATE BINARY NOT NULL,
    description TEXT COLLATE BINARY NOT NULL,
    pin_names TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_articles_project ON articles (project_id);

CREATE TABLE attribute_defs (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    attr_key TEXT COLLATE BINARY NOT NULL,
    value_type TEXT COLLATE BINARY NOT NULL,
    unit TEXT COLLATE BINARY,
    description TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_attribute_defs_project ON attribute_defs (project_id);

CREATE TABLE devices (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    tag TEXT COLLATE BINARY NOT NULL,
    function_id BLOB,
    location_id BLOB,
    product_id BLOB,
    article_id BLOB,
    description TEXT COLLATE BINARY NOT NULL,
    attributes TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_devices_project ON devices (project_id);

CREATE TABLE pins (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    device_id BLOB,
    terminal_id BLOB,
    name TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_pins_project ON pins (project_id);

CREATE TABLE terminal_strips (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    tag TEXT COLLATE BINARY NOT NULL,
    function_id BLOB,
    location_id BLOB,
    product_id BLOB,
    description TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_terminal_strips_project ON terminal_strips (project_id);

CREATE TABLE terminals (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    strip_id BLOB NOT NULL,
    name TEXT COLLATE BINARY NOT NULL,
    sort_position INTEGER NOT NULL,
    bridge_group INTEGER
);
CREATE INDEX ix_terminals_project ON terminals (project_id);

CREATE TABLE cable_types (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    name TEXT COLLATE BINARY NOT NULL,
    cross_section_mm2 REAL,
    shielded INTEGER NOT NULL,
    core_names TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_cable_types_project ON cable_types (project_id);

CREATE TABLE cables (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    tag TEXT COLLATE BINARY NOT NULL,
    function_id BLOB,
    location_id BLOB,
    product_id BLOB,
    cable_type_id BLOB,
    length_m REAL
);
CREATE INDEX ix_cables_project ON cables (project_id);

CREATE TABLE cores (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    cable_id BLOB NOT NULL,
    name TEXT COLLATE BINARY NOT NULL
);
CREATE INDEX ix_cores_project ON cores (project_id);

CREATE TABLE connections (
    id BLOB NOT NULL PRIMARY KEY,
    project_id BLOB NOT NULL,
    rev INTEGER NOT NULL,
    from_pin_id BLOB NOT NULL,
    to_pin_id BLOB NOT NULL,
    core_id BLOB,
    cross_section_mm2 REAL,
    color TEXT COLLATE BINARY,
    potential_name TEXT COLLATE BINARY
);
CREATE INDEX ix_connections_project ON connections (project_id);

-- Command journal: undo/redo history and change log.
CREATE TABLE journal (
    project_id BLOB NOT NULL,
    seq INTEGER NOT NULL,
    state TEXT COLLATE BINARY NOT NULL,
    entry TEXT COLLATE BINARY NOT NULL,
    PRIMARY KEY (project_id, seq)
);
