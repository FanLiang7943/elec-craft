-- elec-craft schema v4 (SQLite dialect): user accounts of the multi-user server.

CREATE TABLE users (
    name TEXT COLLATE BINARY NOT NULL PRIMARY KEY,
    password_hash TEXT COLLATE BINARY NOT NULL,
    role TEXT COLLATE BINARY NOT NULL
);
