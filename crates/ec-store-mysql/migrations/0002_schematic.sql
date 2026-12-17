-- elec-craft schema v2 (MySQL 8.0 dialect): schematic sheets, symbol instances, wires.
-- The statements are idempotent so the script may be run manually beforehand.

CREATE TABLE IF NOT EXISTS sheets (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    number BIGINT NOT NULL,
    title VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    function_id BINARY(16) NULL,
    width_mm DOUBLE NOT NULL,
    height_mm DOUBLE NOT NULL,
    column_count BIGINT NOT NULL,
    KEY ix_sheets_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS symbol_instances (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    sheet_id BINARY(16) NOT NULL,
    device_id BINARY(16) NOT NULL,
    symbol VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    x DOUBLE NOT NULL,
    y DOUBLE NOT NULL,
    rotation BIGINT NOT NULL,
    role VARCHAR(16) COLLATE utf8mb4_bin NOT NULL,
    pin_map TEXT COLLATE utf8mb4_bin NOT NULL,
    KEY ix_symbol_instances_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;

CREATE TABLE IF NOT EXISTS wires (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    sheet_id BINARY(16) NOT NULL,
    connection_id BINARY(16) NOT NULL,
    from_end VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    to_end VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    vertices TEXT COLLATE utf8mb4_bin NOT NULL,
    KEY ix_wires_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;
