-- elec-craft schema v1 (MySQL 8.0 dialect).
-- UUIDs are stored as BINARY(16); JSON columns are serialized by Rust.
-- Referential integrity is enforced by the domain model, not by the database.
-- The statements are idempotent so the script may be run manually beforehand.

CREATE TABLE IF NOT EXISTS projects (
    id BINARY(16) NOT NULL PRIMARY KEY,
    rev BIGINT NOT NULL,
    code VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    name VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    UNIQUE KEY ux_projects_code (code)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS structure_nodes (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    aspect VARCHAR(16) COLLATE utf8mb4_bin NOT NULL,
    code VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    description TEXT COLLATE utf8mb4_bin NOT NULL,
    parent_id BINARY(16) NULL,
    KEY ix_structure_nodes_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS articles (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    part_number VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    manufacturer VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    description TEXT COLLATE utf8mb4_bin NOT NULL,
    pin_names TEXT COLLATE utf8mb4_bin NOT NULL,
    KEY ix_articles_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS attribute_defs (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    attr_key VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    value_type VARCHAR(16) COLLATE utf8mb4_bin NOT NULL,
    unit VARCHAR(64) COLLATE utf8mb4_bin NULL,
    description TEXT COLLATE utf8mb4_bin NOT NULL,
    KEY ix_attribute_defs_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS devices (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    tag VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    function_id BINARY(16) NULL,
    location_id BINARY(16) NULL,
    product_id BINARY(16) NULL,
    article_id BINARY(16) NULL,
    description TEXT COLLATE utf8mb4_bin NOT NULL,
    attributes TEXT COLLATE utf8mb4_bin NOT NULL,
    KEY ix_devices_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS pins (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    device_id BINARY(16) NULL,
    terminal_id BINARY(16) NULL,
    name VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    KEY ix_pins_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS terminal_strips (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    tag VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    function_id BINARY(16) NULL,
    location_id BINARY(16) NULL,
    product_id BINARY(16) NULL,
    description TEXT COLLATE utf8mb4_bin NOT NULL,
    KEY ix_terminal_strips_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS terminals (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    strip_id BINARY(16) NOT NULL,
    name VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    sort_position BIGINT NOT NULL,
    bridge_group BIGINT NULL,
    KEY ix_terminals_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS cable_types (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    name VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    cross_section_mm2 DOUBLE NULL,
    shielded INTEGER NOT NULL,
    core_names TEXT COLLATE utf8mb4_bin NOT NULL,
    KEY ix_cable_types_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS cables (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    tag VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    function_id BINARY(16) NULL,
    location_id BINARY(16) NULL,
    product_id BINARY(16) NULL,
    cable_type_id BINARY(16) NULL,
    length_m DOUBLE NULL,
    KEY ix_cables_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS cores (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    cable_id BINARY(16) NOT NULL,
    name VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    KEY ix_cores_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS connections (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    from_pin_id BINARY(16) NOT NULL,
    to_pin_id BINARY(16) NOT NULL,
    core_id BINARY(16) NULL,
    cross_section_mm2 DOUBLE NULL,
    color VARCHAR(64) COLLATE utf8mb4_bin NULL,
    potential_name VARCHAR(255) COLLATE utf8mb4_bin NULL,
    KEY ix_connections_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

-- Command journal: undo/redo history and change log.
CREATE TABLE IF NOT EXISTS journal (
    project_id BINARY(16) NOT NULL,
    seq BIGINT NOT NULL,
    state VARCHAR(16) COLLATE utf8mb4_bin NOT NULL,
    entry MEDIUMTEXT COLLATE utf8mb4_bin NOT NULL,
    PRIMARY KEY (project_id, seq)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;
