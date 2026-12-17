-- elec-craft schema v3 (MySQL 8.0 dialect): project symbol definitions.
-- The statements are idempotent so the script may be run manually beforehand.

CREATE TABLE IF NOT EXISTS symbol_defs (
    id BINARY(16) NOT NULL PRIMARY KEY,
    project_id BINARY(16) NOT NULL,
    rev BIGINT NOT NULL,
    name VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    definition MEDIUMTEXT COLLATE utf8mb4_bin NOT NULL,
    KEY ix_symbol_defs_project (project_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;
