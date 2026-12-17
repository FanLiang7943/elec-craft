-- elec-craft schema v4 (MySQL 8.0 dialect): user accounts of the multi-user server.
-- The statements are idempotent so the script may be run manually beforehand.

CREATE TABLE IF NOT EXISTS users (
    name VARCHAR(64) COLLATE utf8mb4_bin NOT NULL PRIMARY KEY,
    password_hash VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    role VARCHAR(16) COLLATE utf8mb4_bin NOT NULL
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_bin;
